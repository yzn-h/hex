//! Speech in a second language that a Cohere Transcribe 2 decode lost,
//! transcribed again on its own (Labs › Mixed-language dictation).
//!
//! Cohere Transcribe 2 keeps writing in the script it started with. Started
//! in Arabic, it writes English words and sentences in Latin as it hears them.
//! Started in English, it loses a later Arabic sentence in one of two ways,
//! with or without a language hint, and so does Cohere's hosted API:
//!
//! - It drops the sentence, which leaves a hole in the run's word timeline
//!   where the speech detector still hears speech ([`holes`]).
//! - It spells the sentence in Latin letters ("Assalamu alaikum"), which
//!   leaves a stretch of speech whose words are all Latin ([`latin_pieces`]).
//!
//! Decoded alone, such a stretch starts in its own language. A hole's text
//! goes back between the words around it; a Latin stretch's words are
//! replaced only when the stretch alone comes back in another script, so a
//! stretch that was English all along keeps the run's own words. Only those
//! stretches are decoded again: cutting a clip at every pause loses the
//! context a sentence the model already switched inside needs, and a sliver
//! under a second turns into an invented "Thank you.".

use std::borrow::Cow;
use std::ops::Range;

use crate::transcription::cjk_spacing::join_pieces;

/// 16 kHz samples per millisecond.
const SAMPLES_PER_MS: usize = 16;

/// The least detected speech a hole must hold to be decoded again. Shorter
/// stretches are a breath, a click, or a word the aligner timed tightly, and a
/// decode of under a second of audio invents text rather than hearing it.
const MIN_SKIPPED_MS: usize = 1_000;

/// How far detected speech may reach into the gap beside a word and still be
/// that word: the speech detector pads its segments, and the aligner times a
/// word's edges tighter than its sound.
const WORD_EDGE_MS: usize = 150;

/// The most holes one run decodes again, so a clip the model barely heard
/// costs a bounded number of extra decodes rather than one per pause.
const MAX_HOLES: usize = 4;

/// The shortest stretch of speech checked for a sentence spelled in Latin
/// letters. Alone, a shorter one is too little audio for the model to tell
/// its language, and a tail under a second invents text.
const MIN_CHECKED_MS: usize = 1_500;

/// Detected speech this close to the next stretch is the same stretch: a
/// breath inside a sentence, not a pause between two.
const JOIN_GAP_MS: usize = 250;

/// The most Latin stretches one run decodes again.
const MAX_CHECKED: usize = 6;

/// `options` asking for word times, which show where the run lost speech:
/// unchanged when it already does.
pub(crate) fn worded(options: &transcribe_cpp::RunOptions) -> Cow<'_, transcribe_cpp::RunOptions> {
    if wants_words(options.timestamps) {
        Cow::Borrowed(options)
    } else {
        Cow::Owned(transcribe_cpp::RunOptions {
            timestamps: transcribe_cpp::TimestampKind::Word,
            ..options.clone()
        })
    }
}

fn wants_words(kind: transcribe_cpp::TimestampKind) -> bool {
    matches!(
        kind,
        transcribe_cpp::TimestampKind::Word | transcribe_cpp::TimestampKind::Token
    )
}

/// Drops the word rows a [`worded`] run added when the caller asked for
/// coarser timings, as a run at those timings returns them.
pub(crate) fn keep_timings(
    transcript: &mut transcribe_cpp::Transcript,
    asked: transcribe_cpp::TimestampKind,
) {
    if wants_words(asked) {
        return;
    }
    transcript.words.clear();
    for segment in &mut transcript.segments {
        segment.first_word = 0;
        segment.n_words = 0;
    }
}

/// One stretch of a run's audio to decode again.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Stretch {
    /// The samples decoded alone.
    pub(crate) samples: Range<usize>,
    /// The run's words it replaces: none for a hole (the words before it
    /// end where the range starts), the Latin words for a checked stretch.
    pub(crate) words: Range<usize>,
}

impl Stretch {
    fn is_hole(&self) -> bool {
        self.words.is_empty()
    }
}

/// Decodes each hole and each Latin stretch in `transcript` (a run over
/// `samples` with word times) again with `decode` and puts what it hears
/// back in place. `speech` is the detector's speech in `samples`; without it
/// nothing runs. A run in a non-Latin script with no holes costs nothing
/// more; a Latin one costs a decode of each longer stretch. A stretch whose
/// decode stops at the output limit keeps the run's own text; any other
/// failure (a cancel, a failed GPU) fails the run as a plain one would.
pub(crate) fn recover(
    samples: &[f32],
    transcript: &mut transcribe_cpp::Transcript,
    speech: Option<Vec<Range<usize>>>,
    mut decode: impl FnMut(&[f32]) -> transcribe_cpp::Result<transcribe_cpp::Transcript>,
) -> transcribe_cpp::Result<()> {
    let Some(speech) = speech else {
        return Ok(());
    };
    let spans: Vec<(i64, i64)> = transcript
        .words
        .iter()
        .map(|word| (word.t0_ms, word.t1_ms))
        .collect();
    let mut stretches = holes(&spans, &speech, samples.len());
    let holes = stretches.len();
    let mut pieces = latin_pieces(&transcript.words, &speech, samples.len());
    // A hole between two of a stretch's words is the surer sign: keep it, and
    // leave that stretch's words as the run wrote them.
    pieces.retain(|piece| {
        !stretches
            .iter()
            .any(|hole| piece.words.start < hole.words.start && hole.words.start < piece.words.end)
    });
    stretches.extend(pieces);
    if stretches.is_empty() {
        return Ok(());
    }
    // The last stretch first, so the word ranges before it still hold when
    // it is put back; a stretch's words come before the hole after them.
    stretches.sort_by_key(|stretch| std::cmp::Reverse((stretch.words.start, stretch.words.end)));
    let (mut recovered, mut rewritten) = (0, 0);
    for stretch in &stretches {
        let mut piece = samples[stretch.samples.clone()].to_vec();
        crate::dictation::pad_for_parakeet(&mut piece);
        let again = match decode(&piece) {
            Ok(again) => again,
            Err(error @ transcribe_cpp::Error::OutputTruncated { .. }) => {
                tracing::warn!(%error, "kept the run's own text over a stretch decoded again");
                continue;
            }
            Err(error) => return Err(error),
        };
        if stretch.is_hole() {
            recovered += usize::from(replace(transcript, stretch, again));
        } else if script(&again.text) == Some(Script::Other) {
            rewritten += usize::from(replace(transcript, stretch, again));
        }
    }
    tracing::info!(
        holes,
        recovered,
        checked = stretches.len() - holes,
        rewritten,
        "decoded speech in a second language again"
    );
    Ok(())
}

/// Whether `transcript`'s words time all of its text, so a gap between them
/// is speech the model skipped. A run with no words heard nothing it could
/// write, and decoding the same audio again only repeats that; a segment
/// whose alignment failed keeps its text without words, and its audio would
/// read as a hole and be written twice.
pub(crate) fn words_time_the_text(transcript: &transcribe_cpp::Transcript) -> bool {
    !transcript.words.is_empty()
        && transcript
            .segments
            .iter()
            .all(|segment| segment.text.trim().is_empty() || segment.n_words > 0)
}

fn samples_at(ms: i64) -> usize {
    usize::try_from(ms.max(0))
        .unwrap_or(0)
        .saturating_mul(SAMPLES_PER_MS)
}

/// The holes in a run over `len` samples whose `words` (start and end, in ms
/// from the run's start, in order) leave at least [`MIN_SKIPPED_MS`] of
/// `speech` (detected speech sample ranges) uncovered, most speech first and
/// at most [`MAX_HOLES`], returned in timeline order.
pub(crate) fn holes(words: &[(i64, i64)], speech: &[Range<usize>], len: usize) -> Vec<Stretch> {
    let edge = WORD_EDGE_MS * SAMPLES_PER_MS;
    let mut found = Vec::new();
    for words_before in 0..=words.len() {
        let start = match words_before {
            0 => 0,
            n => samples_at(words[n - 1].1),
        }
        .min(len);
        let end = words
            .get(words_before)
            .map_or(len, |word| samples_at(word.0))
            .min(len);
        if end <= start {
            continue;
        }
        // Detected speech inside the gap, less the slack beside a real word.
        let inner_start = if words_before == 0 {
            start
        } else {
            start + edge
        };
        let inner_end = if words_before == words.len() {
            end
        } else {
            end.saturating_sub(edge)
        };
        let heard: usize = speech
            .iter()
            .map(|span| {
                span.end
                    .min(inner_end)
                    .saturating_sub(span.start.max(inner_start))
            })
            .sum();
        if heard >= MIN_SKIPPED_MS * SAMPLES_PER_MS {
            found.push((
                heard,
                Stretch {
                    samples: start..end,
                    words: words_before..words_before,
                },
            ));
        }
    }
    found.sort_by_key(|(heard, _)| std::cmp::Reverse(*heard));
    found.truncate(MAX_HOLES);
    let mut holes: Vec<Stretch> = found.into_iter().map(|(_, hole)| hole).collect();
    holes.sort_by_key(|hole| hole.samples.start);
    holes
}

/// The stretches of `speech` in a run over `len` samples, each at least
/// [`MIN_CHECKED_MS`] long once breaths are joined, whose `words` are all in
/// Latin letters: where a sentence in another script may have been spelled
/// in Latin. Each runs between the words around it, so its decode never
/// hears part of a neighbour; at most [`MAX_CHECKED`], in timeline order. A
/// run spoken in one stretch has none.
pub(crate) fn latin_pieces(
    words: &[transcribe_cpp::Word],
    speech: &[Range<usize>],
    len: usize,
) -> Vec<Stretch> {
    let mut joined: Vec<Range<usize>> = Vec::new();
    for span in speech {
        match joined.last_mut() {
            Some(last) if span.start <= last.end + JOIN_GAP_MS * SAMPLES_PER_MS => {
                last.end = last.end.max(span.end);
            }
            _ => joined.push(span.clone()),
        }
    }
    let middle =
        |word: &transcribe_cpp::Word| samples_at((word.t0_ms + word.t1_ms.max(word.t0_ms)) / 2);
    let mut pieces = Vec::new();
    for span in joined {
        if span.len() < MIN_CHECKED_MS * SAMPLES_PER_MS {
            continue;
        }
        let first = words.partition_point(|word| middle(word) < span.start);
        let end = words.partition_point(|word| middle(word) < span.end);
        // A stretch holding every word is the run itself: alone it starts in
        // the same script and comes back the same.
        if first >= end || (first == 0 && end == words.len()) {
            continue;
        }
        let text = words[first..end]
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if script(&text) != Some(Script::Latin) {
            continue;
        }
        let start = first
            .checked_sub(1)
            .map_or(0, |before| samples_at(words[before].t1_ms))
            .max(span.start);
        let stop = words
            .get(end)
            .map_or(len, |after| samples_at(after.t0_ms))
            .min(span.end)
            .min(len);
        if start < stop {
            pieces.push(Stretch {
                samples: start..stop,
                words: first..end,
            });
        }
        if pieces.len() == MAX_CHECKED {
            break;
        }
    }
    pieces
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Script {
    /// Latin letters, with or without accents (English, Vietnamese).
    Latin,
    /// Any other letters (Arabic, Greek, Chinese, Japanese, Korean).
    Other,
}

/// The script four in five of `text`'s letters are in, or `None` for text
/// with no letters or a mix.
pub(crate) fn script(text: &str) -> Option<Script> {
    let (mut latin, mut other) = (0usize, 0usize);
    for letter in text.chars().filter(|c| c.is_alphabetic()) {
        if matches!(letter, 'A'..='Z' | 'a'..='z' | '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}')
        {
            latin += 1;
        } else {
            other += 1;
        }
    }
    let letters = latin + other;
    if letters == 0 {
        None
    } else if latin * 5 >= letters * 4 {
        Some(Script::Latin)
    } else if other * 5 >= letters * 4 {
        Some(Script::Other)
    } else {
        None
    }
}

/// Puts `again`, the transcript of `stretch`'s audio alone, in place of the
/// stretch's words in `transcript` (between the words around a hole): its
/// text, its words (moved onto the run's timeline), and the segment that
/// holds them. Returns whether anything changed; a run whose text no longer
/// lines up with its words is left as it was.
pub(crate) fn replace(
    transcript: &mut transcribe_cpp::Transcript,
    stretch: &Stretch,
    again: transcribe_cpp::Transcript,
) -> bool {
    let added = again.text.trim();
    if added.is_empty() {
        return false;
    }
    let words = stretch.words.start.min(transcript.words.len())
        ..stretch.words.end.min(transcript.words.len());
    let Some(cut) = text_span(&transcript.text, &transcript.words, &words) else {
        return false;
    };
    let added = seam(added, &transcript.text[cut.end..]);
    let segment = segment_at(&transcript.segments, &words);
    // The segment's own text span, read while its words are still the run's.
    let segment_cut = segment.and_then(|index| {
        let row = &transcript.segments[index];
        let first = usize::try_from(row.first_word.max(0))
            .unwrap_or(0)
            .min(words.start);
        let local = first..words.end;
        let skip = words.start - first;
        text_span(
            &row.text,
            &transcript.words[local.clone()],
            &(skip..local.len()),
        )
    });

    transcript.text = join_at(&transcript.text, cut, &added);
    let offset_ms = i64::try_from(stretch.samples.start / SAMPLES_PER_MS).unwrap_or(i64::MAX);
    let seg_index = segment.map_or(0, |index| i32::try_from(index).unwrap_or(i32::MAX));
    let new_words: Vec<transcribe_cpp::Word> = again
        .words
        .into_iter()
        .filter(|word| !word.text.trim().is_empty())
        .map(|word| transcribe_cpp::Word {
            t0_ms: word.t0_ms.max(0).saturating_add(offset_ms),
            t1_ms: word.t1_ms.max(word.t0_ms).max(0).saturating_add(offset_ms),
            seg_index,
            first_token: -1,
            n_tokens: 0,
            text: word.text,
        })
        .collect();
    let delta = i32::try_from(new_words.len()).unwrap_or(i32::MAX)
        - i32::try_from(words.len()).unwrap_or(i32::MAX);
    transcript.words.splice(words, new_words);

    if let Some(index) = segment {
        let single = transcript.segments.len() == 1;
        let full_text = transcript.text.clone();
        let stretch_ms =
            offset_ms..i64::try_from(stretch.samples.end / SAMPLES_PER_MS).unwrap_or(i64::MAX);
        let row = &mut transcript.segments[index];
        if single {
            row.text = full_text;
        } else if let Some(cut) = segment_cut {
            row.text = join_at(&row.text, cut, &added);
        }
        row.n_words = row.n_words.saturating_add(delta).max(0);
        row.t0_ms = row.t0_ms.min(stretch_ms.start);
        row.t1_ms = row.t1_ms.max(stretch_ms.end);
        for later in &mut transcript.segments[index + 1..] {
            later.first_word = later.first_word.saturating_add(delta).max(0);
        }
    }
    true
}

/// Puts the transcript of a hole's audio alone back between the words
/// around it; see [`replace`].
#[cfg(test)]
pub(crate) fn splice(
    transcript: &mut transcribe_cpp::Transcript,
    hole: &Stretch,
    recovered: transcribe_cpp::Transcript,
) -> bool {
    replace(transcript, hole, recovered)
}

/// The bytes of `text` that `words[range]` span, from just after the word
/// before them to just after the last of them (an empty span after the word
/// before a hole); `None` when a word's text is not where the one before it
/// left off.
fn text_span(
    text: &str,
    words: &[transcribe_cpp::Word],
    range: &Range<usize>,
) -> Option<Range<usize>> {
    let start = text_after_words(text, 0, &words[..range.start])?;
    let end = text_after_words(text, start, &words[range.clone()])?;
    Some(start..end)
}

/// The byte offset in `text` just after `words`, found in order from `at`.
fn text_after_words(text: &str, mut at: usize, words: &[transcribe_cpp::Word]) -> Option<usize> {
    for word in words {
        let needle = word.text.trim();
        if needle.is_empty() {
            continue;
        }
        at += text[at..].find(needle)? + needle.len();
    }
    Some(at)
}

/// `text` with `cut` replaced by `added`, spaced as pieces of a long clip are
/// (no space between Chinese or Japanese characters).
fn join_at(text: &str, cut: Range<usize>, added: &str) -> String {
    join_pieces([&text[..cut.start], added, &text[cut.end..]])
}

/// `added` as it sits before `rest`: a sentence the model closed with a full
/// stop drops it when `rest` carries on in lower case ("I told my mom, إن شاء
/// الله سأزورك غدا and she was happy").
fn seam(added: &str, rest: &str) -> String {
    let continues = rest
        .trim_start()
        .chars()
        .next()
        .is_some_and(char::is_lowercase);
    match added.strip_suffix(['.', '。']) {
        Some(open) if continues => open.trim_end().to_owned(),
        _ => added.to_owned(),
    }
}

/// The segment that holds `words`: the one holding its first word, or for a
/// hole the word before it, else the first segment.
fn segment_at(segments: &[transcribe_cpp::Segment], words: &Range<usize>) -> Option<usize> {
    if segments.is_empty() {
        return None;
    }
    let anchor = if words.is_empty() {
        let Some(previous) = words.start.checked_sub(1) else {
            return Some(0);
        };
        previous
    } else {
        words.start
    };
    let anchor = i32::try_from(anchor).unwrap_or(i32::MAX);
    Some(
        segments
            .iter()
            .position(|segment| {
                segment.n_words > 0
                    && segment.first_word <= anchor
                    && anchor < segment.first_word.saturating_add(segment.n_words)
            })
            .unwrap_or(segments.len() - 1),
    )
}

#[cfg(test)]
#[path = "mixed_language_tests.rs"]
mod tests;
