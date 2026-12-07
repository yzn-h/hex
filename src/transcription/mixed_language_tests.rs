use super::*;

fn ms(at: usize) -> usize {
    at * SAMPLES_PER_MS
}

/// Detected speech that is one stretch.
fn one_span(span: Range<usize>) -> Vec<Range<usize>> {
    vec![span]
}

fn word(t0_ms: i64, t1_ms: i64, text: &str) -> transcribe_cpp::Word {
    transcribe_cpp::Word {
        t0_ms,
        t1_ms,
        text: text.into(),
        ..Default::default()
    }
}

fn run(text: &str, words: Vec<transcribe_cpp::Word>) -> transcribe_cpp::Transcript {
    let n_words = i32::try_from(words.len()).unwrap();
    let end = words.last().map_or(0, |word| word.t1_ms);
    transcribe_cpp::Transcript {
        text: text.into(),
        segments: vec![transcribe_cpp::Segment {
            t0_ms: 0,
            t1_ms: end,
            n_words,
            text: text.into(),
            ..Default::default()
        }],
        words,
        ..Default::default()
    }
}

fn spans(words: &[transcribe_cpp::Word]) -> Vec<(i64, i64)> {
    words.iter().map(|word| (word.t0_ms, word.t1_ms)).collect()
}

/// Cohere Transcribe 2 (2B, Q8_0) on "Good morning everyone, thanks for
/// joining the meeting. <Arabic sentence> Please share your updates after
/// that.": its words stop at 2.85 s and pick up at 8.02 s, and the detector
/// hears the Arabic sentence from 3.45 s to 7.46 s.
fn english_first() -> transcribe_cpp::Transcript {
    run(
        "Good morning, everyone. Thanks for joining the meeting. Please share your updates after that.",
        vec![
            word(0, 180, "Good"),
            word(180, 540, "morning,"),
            word(540, 1190, "everyone."),
            word(1460, 1760, "Thanks"),
            word(1760, 1900, "for"),
            word(1900, 2320, "joining"),
            word(2320, 2400, "the"),
            word(2400, 2850, "meeting."),
            word(8020, 8280, "Please"),
            word(8280, 8530, "share"),
            word(8530, 8710, "your"),
            word(8720, 9170, "updates"),
            word(9170, 9510, "after"),
            word(9510, 9830, "that."),
        ],
    )
}

fn english_first_speech() -> Vec<Range<usize>> {
    vec![ms(60)..ms(2900), ms(3450)..ms(7460), ms(8040)..ms(9900)]
}

#[test]
fn a_skipped_sentence_is_one_hole_between_its_neighbours() {
    let transcript = english_first();
    let holes = holes(
        &spans(&transcript.words),
        &english_first_speech(),
        ms(10_080),
    );
    assert_eq!(
        holes,
        vec![Stretch {
            samples: ms(2850)..ms(8020),
            words: 8..8
        }]
    );
}

#[test]
fn a_run_that_heard_every_word_has_no_holes() {
    // The words cover the speech, with the detector's padding and the pauses
    // between sentences left over.
    let words = [(60, 1190), (1460, 2850), (3450, 4800), (8020, 9830)];
    let speech = vec![ms(0)..ms(2950), ms(3350)..ms(4950), ms(7900)..ms(10_000)];
    assert!(holes(&words, &speech, ms(10_080)).is_empty());
}

#[test]
fn speech_under_a_second_is_not_a_hole() {
    let words = [(0, 2000), (3200, 5000)];
    // 900 ms of speech in a 1.2 s gap: a breath or a word timed tightly.
    let speech = vec![ms(0)..ms(2000), ms(2150)..ms(3050), ms(3200)..ms(5000)];
    assert!(holes(&words, &speech, ms(5000)).is_empty());
}

#[test]
fn speech_hugging_a_word_counts_as_that_word() {
    let words = [(0, 1000), (3000, 4000)];
    // The detector pads both words by 150 ms into a gap that holds nothing
    // else, and that padding alone must never read as skipped speech.
    let speech = vec![ms(0)..ms(1150), ms(2850)..ms(4000)];
    assert!(holes(&words, &speech, ms(4000)).is_empty());
}

#[test]
fn skipped_speech_before_the_first_word_and_after_the_last_is_found() {
    let words = [(3000, 5000)];
    let speech = vec![ms(200)..ms(2600), ms(3000)..ms(5000), ms(5400)..ms(7800)];
    assert_eq!(
        holes(&words, &speech, ms(8000)),
        vec![
            Stretch {
                samples: 0..ms(3000),
                words: 0..0
            },
            Stretch {
                samples: ms(5000)..ms(8000),
                words: 1..1
            },
        ]
    );
}

#[test]
fn a_run_with_no_words_over_speech_is_one_hole() {
    let speech = one_span(ms(500)..ms(4000));
    assert_eq!(
        holes(&[], &speech, ms(5000)),
        vec![Stretch {
            samples: 0..ms(5000),
            words: 0..0
        }]
    );
}

#[test]
fn only_the_largest_holes_are_decoded_again_in_timeline_order() {
    let mut words = Vec::new();
    let mut speech = Vec::new();
    // Six holes, the nth holding n + 1 seconds of speech.
    let mut at = 0;
    for n in 0..6 {
        words.push((i64::try_from(at).unwrap(), i64::try_from(at + 500).unwrap()));
        speech.push(ms(at + 700)..ms(at + 700 + (n + 1) * 1000));
        at += 700 + (n + 1) * 1000 + 200;
    }
    words.push((i64::try_from(at).unwrap(), i64::try_from(at + 500).unwrap()));
    let found = holes(&words, &speech, ms(at + 500));
    assert_eq!(found.len(), MAX_HOLES);
    let before: Vec<usize> = found.iter().map(|hole| hole.words.start).collect();
    assert_eq!(before, vec![3, 4, 5, 6]);
}

#[test]
fn a_skipped_sentence_goes_back_between_its_neighbours() {
    let mut transcript = english_first();
    let hole = Stretch {
        samples: ms(2850)..ms(8020),
        words: 8..8,
    };
    let recovered = run(
        "سنبدأ الآن بمراجعة الخطط الأسبوعية.",
        vec![
            word(600, 1100, "سنبدأ"),
            word(1100, 1500, "الآن"),
            word(1500, 2400, "بمراجعة"),
            word(2400, 3000, "الخطط"),
            word(3000, 4500, "الأسبوعية."),
        ],
    );
    assert!(splice(&mut transcript, &hole, recovered));
    let expected = "Good morning, everyone. Thanks for joining the meeting. سنبدأ الآن بمراجعة الخطط الأسبوعية. Please share your updates after that.";
    assert_eq!(transcript.text, expected);
    assert_eq!(transcript.segments[0].text, expected);
    assert_eq!(transcript.segments[0].n_words, 19);
    let texts: Vec<&str> = transcript.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts[7..10], ["meeting.", "سنبدأ", "الآن"]);
    assert_eq!(texts[12], "الأسبوعية.");
    assert_eq!(texts[13], "Please");
    // The recovered words sit on the run's timeline, between their
    // neighbours.
    assert_eq!(
        (transcript.words[8].t0_ms, transcript.words[12].t1_ms),
        (3450, 7350)
    );
    assert!(
        transcript
            .words
            .windows(2)
            .all(|pair| pair[0].t0_ms <= pair[1].t0_ms)
    );
}

#[test]
fn a_phrase_inside_a_sentence_drops_its_own_full_stop() {
    // Cohere Transcribe 2 (2B) on "So yesterday I told my mom <Arabic
    // phrase> and she was really happy about it." drops the phrase.
    let mut transcript = run(
        "So yesterday I told my mom, and she was really happy about it.",
        vec![
            word(70, 300, "So"),
            word(300, 800, "yesterday"),
            word(800, 900, "I"),
            word(900, 1100, "told"),
            word(1100, 1300, "my"),
            word(1300, 1840, "mom,"),
            word(5100, 5300, "and"),
            word(5300, 5500, "she"),
            word(5500, 5700, "was"),
            word(5700, 6000, "really"),
            word(6000, 6400, "happy"),
            word(6400, 6600, "about"),
            word(6600, 6900, "it."),
        ],
    );
    let hole = Stretch {
        samples: ms(1840)..ms(5100),
        words: 6..6,
    };
    let recovered = run(
        "إن شاء الله سأزورك غدا.",
        vec![
            word(300, 500, "إن"),
            word(500, 800, "شاء"),
            word(800, 1200, "الله"),
            word(1200, 2100, "سأزورك"),
            word(2100, 2900, "غدا."),
        ],
    );
    assert!(splice(&mut transcript, &hole, recovered));
    assert_eq!(
        transcript.text,
        "So yesterday I told my mom, إن شاء الله سأزورك غدا and she was really happy about it."
    );
}

#[test]
fn a_sentence_before_a_new_sentence_keeps_its_full_stop() {
    assert_eq!(seam("Thanks.", " Please share."), "Thanks.");
    assert_eq!(seam("Thanks.", ""), "Thanks.");
    assert_eq!(seam("Thanks.", " and more."), "Thanks");
    assert_eq!(seam("ありがとう。", "and more"), "ありがとう");
    assert_eq!(seam("Thanks!", " and more."), "Thanks!");
}

#[test]
fn recovered_speech_before_the_first_word_leads_the_text() {
    let mut transcript = run(
        "Please share your updates.",
        vec![
            word(3000, 3300, "Please"),
            word(3300, 3600, "share"),
            word(3600, 3800, "your"),
            word(3800, 4300, "updates."),
        ],
    );
    let hole = Stretch {
        samples: 0..ms(3000),
        words: 0..0,
    };
    let recovered = run(
        "مرحبا بكم.",
        vec![word(200, 900, "مرحبا"), word(900, 1500, "بكم.")],
    );
    assert!(splice(&mut transcript, &hole, recovered));
    assert_eq!(transcript.text, "مرحبا بكم. Please share your updates.");
    assert_eq!(transcript.words[0].text, "مرحبا");
    assert_eq!(transcript.words[2].text, "Please");
    assert_eq!(transcript.segments[0].t0_ms, 0);
}

#[test]
fn recovered_speech_after_the_last_word_ends_the_text() {
    let mut transcript = run(
        "Good morning.",
        vec![word(0, 400, "Good"), word(400, 900, "morning.")],
    );
    let hole = Stretch {
        samples: ms(900)..ms(4000),
        words: 2..2,
    };
    let recovered = run(
        "صباح الخير.",
        vec![word(300, 800, "صباح"), word(800, 1400, "الخير.")],
    );
    assert!(splice(&mut transcript, &hole, recovered));
    assert_eq!(transcript.text, "Good morning. صباح الخير.");
    assert_eq!(transcript.words[3].t1_ms, 2300);
    assert_eq!(transcript.segments[0].t1_ms, 4000);
}

#[test]
fn chinese_or_japanese_recovered_beside_chinese_joins_without_a_space() {
    let mut transcript = run("我们开始吧。", vec![word(0, 1000, "我们开始吧。")]);
    let hole = Stretch {
        samples: ms(1000)..ms(3000),
        words: 1..1,
    };
    let recovered = run("今天很好。", vec![word(100, 1200, "今天很好。")]);
    assert!(splice(&mut transcript, &hole, recovered));
    assert_eq!(transcript.text, "我们开始吧。今天很好。");
}

#[test]
fn an_empty_recovery_changes_nothing() {
    let mut transcript = english_first();
    let before = transcript.clone();
    let hole = Stretch {
        samples: ms(2850)..ms(8020),
        words: 8..8,
    };
    assert!(!splice(&mut transcript, &hole, run("  ", Vec::new())));
    assert_eq!(transcript, before);
}

#[test]
fn a_run_whose_words_do_not_line_up_with_its_text_is_left_alone() {
    let mut transcript = english_first();
    transcript.text = "Something else entirely.".into();
    let before = transcript.clone();
    let hole = Stretch {
        samples: ms(2850)..ms(8020),
        words: 8..8,
    };
    assert!(!splice(
        &mut transcript,
        &hole,
        run("سنبدأ.", vec![word(0, 500, "سنبدأ.")])
    ));
    assert_eq!(transcript, before);
}

#[test]
fn a_hole_in_the_second_segment_updates_that_segment_and_shifts_none_before_it() {
    let words = vec![
        word(0, 500, "One."),
        word(600, 1000, "Two."),
        word(31_000, 31_400, "Three."),
        word(35_000, 35_400, "Four."),
    ];
    let mut transcript = transcribe_cpp::Transcript {
        text: "One. Two. Three. Four.".into(),
        segments: vec![
            transcribe_cpp::Segment {
                t0_ms: 0,
                t1_ms: 30_000,
                first_word: 0,
                n_words: 2,
                text: "One. Two.".into(),
                ..Default::default()
            },
            transcribe_cpp::Segment {
                t0_ms: 30_000,
                t1_ms: 36_000,
                first_word: 2,
                n_words: 2,
                text: "Three. Four.".into(),
                ..Default::default()
            },
        ],
        words,
        ..Default::default()
    };
    let hole = Stretch {
        samples: ms(31_400)..ms(35_000),
        words: 3..3,
    };
    let recovered = run("ثلاثة.", vec![word(500, 1500, "ثلاثة.")]);
    assert!(splice(&mut transcript, &hole, recovered));
    assert_eq!(transcript.text, "One. Two. Three. ثلاثة. Four.");
    assert_eq!(transcript.segments[0].text, "One. Two.");
    assert_eq!(transcript.segments[0].n_words, 2);
    assert_eq!(transcript.segments[1].text, "Three. ثلاثة. Four.");
    assert_eq!(transcript.segments[1].n_words, 3);
    assert_eq!(transcript.words[3].seg_index, 1);
}

#[test]
fn only_a_run_whose_words_time_all_its_text_is_searched_for_holes() {
    assert!(words_time_the_text(&english_first()));
    // Nothing written: decoding the same audio again would only repeat that.
    assert!(!words_time_the_text(&run("", Vec::new())));
    // Text whose alignment failed: its audio would read as one long hole.
    assert!(!words_time_the_text(&run("Good morning.", Vec::new())));
    let mut two = english_first();
    two.segments.push(transcribe_cpp::Segment {
        t0_ms: 30_000,
        t1_ms: 35_000,
        first_word: 14,
        n_words: 0,
        text: "Unaligned.".into(),
        ..Default::default()
    });
    assert!(!words_time_the_text(&two));
}

fn arabic_sentence() -> transcribe_cpp::Transcript {
    run(
        "سنبدأ الآن بمراجعة الخطط الأسبوعية.",
        vec![word(600, 1100, "سنبدأ"), word(1100, 4500, "الأسبوعية.")],
    )
}

#[test]
fn without_the_detector_nothing_is_decoded_again() {
    let mut transcript = english_first();
    let before = transcript.clone();
    let samples = vec![0.0; ms(10_080)];
    let result = recover(&samples, &mut transcript, None, |_| {
        panic!("no second decode without the detector")
    });
    assert!(result.is_ok());
    assert_eq!(transcript, before);
}

#[test]
fn a_run_spoken_in_one_stretch_that_heard_everything_is_decoded_once() {
    let mut transcript = run(
        "Good morning, everyone.",
        vec![
            word(100, 900, "Good"),
            word(900, 1800, "morning,"),
            word(1800, 2900, "everyone."),
        ],
    );
    let samples = vec![0.0; ms(3000)];
    let result = recover(
        &samples,
        &mut transcript,
        Some(one_span(ms(60)..ms(2950))),
        |_| panic!("no hole and no stretch but the run itself, no second decode"),
    );
    assert!(result.is_ok());
}

#[test]
fn the_hole_alone_is_decoded_and_spliced_back() {
    let mut transcript = english_first();
    let samples: Vec<f32> = (0..ms(10_080)).map(|at| at as f32).collect();
    let mut heard = Vec::new();
    recover(
        &samples,
        &mut transcript,
        Some(english_first_speech()),
        |piece| {
            heard.push((piece[0], piece.len()));
            // Alone, the English sentences come back in English.
            Ok(if piece[0] == ms(2850) as f32 {
                arabic_sentence()
            } else {
                run("Good morning.", vec![word(0, 400, "Good")])
            })
        },
    )
    .unwrap();
    // The hole is decoded from exactly the samples between "meeting." and
    // "Please"; each English sentence around it is checked on its own.
    assert_eq!(
        heard,
        vec![
            (ms(8040) as f32, ms(9900) - ms(8040)),
            (ms(2850) as f32, ms(8020) - ms(2850)),
            (ms(60) as f32, ms(2900) - ms(60)),
        ]
    );
    assert_eq!(
        transcript.text,
        "Good morning, everyone. Thanks for joining the meeting. سنبدأ الآن بمراجعة الخطط الأسبوعية. Please share your updates after that."
    );
}

#[test]
fn holes_are_decoded_last_first_and_each_lands_in_its_place() {
    let mut transcript = run(
        "One. Two. Three.",
        vec![
            word(0, 500, "One."),
            word(3000, 3500, "Two."),
            word(6000, 6500, "Three."),
        ],
    );
    let samples: Vec<f32> = (0..ms(6500)).map(|at| at as f32).collect();
    let speech = one_span(ms(0)..ms(6500));
    let mut starts = Vec::new();
    recover(&samples, &mut transcript, Some(speech), |piece| {
        starts.push(piece[0]);
        let text = if piece[0] < ms(3000) as f32 {
            "واحد."
        } else {
            "اثنان."
        };
        Ok(run(text, vec![word(100, 2000, text)]))
    })
    .unwrap();
    assert_eq!(starts, vec![ms(3500) as f32, ms(500) as f32]);
    assert_eq!(transcript.text, "One. واحد. Two. اثنان. Three.");
    let texts: Vec<&str> = transcript.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, ["One.", "واحد.", "Two.", "اثنان.", "Three."]);
}

#[test]
fn a_short_hole_is_padded_as_every_short_clip_is() {
    let mut transcript = run(
        "One. Two.",
        vec![word(0, 500, "One."), word(1900, 2400, "Two.")],
    );
    let samples = vec![0.1; ms(2400)];
    let speech = one_span(ms(0)..ms(2400));
    let mut lengths = Vec::new();
    recover(&samples, &mut transcript, Some(speech), |piece| {
        lengths.push(piece.len());
        Ok(run("", Vec::new()))
    })
    .unwrap();
    let mut padded = vec![0.1; ms(1400)];
    crate::dictation::pad_for_parakeet(&mut padded);
    assert_eq!(padded.len(), ms(1500));
    assert_eq!(lengths, vec![padded.len()]);
}

#[test]
fn a_hole_that_runs_to_the_output_limit_keeps_the_runs_own_text() {
    let mut transcript = english_first();
    let before = transcript.clone();
    let samples = vec![0.0; ms(10_080)];
    let result = recover(
        &samples,
        &mut transcript,
        Some(english_first_speech()),
        |_| {
            Err(transcribe_cpp::Error::OutputTruncated {
                message: "cap".into(),
                partial: None,
            })
        },
    );
    assert!(result.is_ok());
    assert_eq!(transcript, before);
}

#[test]
fn a_cancel_while_decoding_a_hole_cancels_the_run() {
    let mut transcript = english_first();
    let samples = vec![0.0; ms(10_080)];
    let result = recover(
        &samples,
        &mut transcript,
        Some(english_first_speech()),
        |_| {
            Err(transcribe_cpp::Error::Aborted {
                message: "cancelled".into(),
                partial: None,
            })
        },
    );
    assert!(matches!(result, Err(transcribe_cpp::Error::Aborted { .. })));
}

#[test]
fn a_run_asked_for_coarser_timings_returns_without_the_added_words() {
    let segment_options = transcribe_cpp::RunOptions {
        timestamps: transcribe_cpp::TimestampKind::Segment,
        ..Default::default()
    };
    assert_eq!(
        worded(&segment_options).timestamps,
        transcribe_cpp::TimestampKind::Word
    );
    let word_options = transcribe_cpp::RunOptions {
        timestamps: transcribe_cpp::TimestampKind::Word,
        ..Default::default()
    };
    assert!(matches!(worded(&word_options), Cow::Borrowed(_)));

    let mut transcript = english_first();
    keep_timings(&mut transcript, transcribe_cpp::TimestampKind::Word);
    assert_eq!(transcript.words.len(), 14);
    keep_timings(&mut transcript, transcribe_cpp::TimestampKind::Segment);
    assert!(transcript.words.is_empty());
    assert_eq!(
        (
            transcript.segments[0].first_word,
            transcript.segments[0].n_words
        ),
        (0, 0)
    );
}

/// Cohere Transcribe 2 (2B, Q8_0) on a real speaker's English sentence, an
/// Arabic greeting, then more English: the greeting comes back spelled in
/// Latin letters between 4.20 s and 6.51 s, and the detector hears it as its
/// own stretch from 4.19 s to 6.62 s. Decoded alone, it comes back in Arabic.
fn spelled_in_latin() -> transcribe_cpp::Transcript {
    run(
        "Hello, my name is Sam. Today we will be talking about Assalamu alaikum wa rahmatullahi wa barakatuh. How to get a lot of friends.",
        vec![
            word(240, 670, "Hello,"),
            word(710, 910, "my"),
            word(910, 1120, "name"),
            word(1120, 1280, "is"),
            word(1280, 1640, "Sam."),
            word(1790, 2260, "Today"),
            word(2260, 2350, "we"),
            word(2350, 2510, "will"),
            word(2520, 2690, "be"),
            word(2690, 3120, "talking"),
            word(3120, 3510, "about"),
            word(4200, 4670, "Assalamu"),
            word(4670, 5110, "alaikum"),
            word(5120, 5180, "wa"),
            word(5180, 5620, "rahmatullahi"),
            word(5620, 5890, "wa"),
            word(5890, 6510, "barakatuh."),
            word(6990, 7550, "How"),
            word(7620, 7720, "to"),
            word(7730, 7990, "get"),
            word(9220, 9330, "a"),
            word(9330, 9600, "lot"),
            word(9600, 9710, "of"),
            word(9710, 10_950, "friends."),
        ],
    )
}

fn spelled_in_latin_speech() -> Vec<Range<usize>> {
    vec![
        ms(290)..ms(3902),
        ms(4194)..ms(6622),
        ms(7010)..ms(8414),
        ms(9218)..ms(10_110),
        ms(10_274)..ms(10_974),
    ]
}

fn arabic_greeting() -> transcribe_cpp::Transcript {
    run(
        "السلام عليكم ورحمة الله وبركاته.",
        vec![
            word(100, 500, "السلام"),
            word(500, 900, "عليكم"),
            word(900, 1400, "ورحمة"),
            word(1400, 1700, "الله"),
            word(1700, 2300, "وبركاته."),
        ],
    )
}

#[test]
fn script_reads_the_letters_four_in_five_are_in() {
    assert_eq!(script("Assalamu alaikum."), Some(Script::Latin));
    assert_eq!(script("Tôi đang làm việc."), Some(Script::Latin));
    assert_eq!(script("السلام عليكم."), Some(Script::Other));
    assert_eq!(script("Γεια σου, 你好"), Some(Script::Other));
    assert_eq!(script("فتحت pull request"), None);
    assert_eq!(script("12, 34."), None);
}

#[test]
fn each_long_stretch_of_latin_words_is_checked_between_its_neighbours() {
    let transcript = spelled_in_latin();
    let pieces = latin_pieces(&transcript.words, &spelled_in_latin_speech(), ms(11_000));
    // "How to get" is 1.4 s, too short to check alone. The 0.9 s and 0.7 s
    // stretches of "a lot of friends." join across their 160 ms breath, and
    // at 1.8 s are long enough.
    assert_eq!(
        pieces,
        vec![
            Stretch {
                samples: ms(290)..ms(3902),
                words: 0..11,
            },
            Stretch {
                samples: ms(4194)..ms(6622),
                words: 11..17,
            },
            Stretch {
                samples: ms(9218)..ms(10_974),
                words: 20..24,
            },
        ]
    );
}

#[test]
fn a_stretch_never_reaches_into_the_words_around_it() {
    let transcript = spelled_in_latin();
    // The detector's padding runs into "talking" and "How": the stretch
    // holds the words whose middles it holds, and stops where its
    // neighbours start.
    let speech = one_span(ms(3000)..ms(7200));
    let pieces = latin_pieces(&transcript.words, &speech, ms(11_000));
    assert_eq!(
        pieces,
        vec![Stretch {
            samples: ms(3120)..ms(6990),
            words: 10..17,
        }]
    );
    let speech = one_span(ms(4000)..ms(6800));
    let pieces = latin_pieces(&transcript.words, &speech, ms(11_000));
    assert_eq!(
        pieces,
        vec![Stretch {
            samples: ms(4000)..ms(6800),
            words: 11..17,
        }]
    );
}

#[test]
fn stretches_in_another_script_or_too_short_are_not_checked() {
    let arabic = arabic_greeting();
    assert!(latin_pieces(&arabic.words, &one_span(ms(0)..ms(2400)), ms(2400)).is_empty());
    let transcript = spelled_in_latin();
    assert!(
        latin_pieces(
            &transcript.words,
            &one_span(ms(9218)..ms(10_110)),
            ms(11_000)
        )
        .is_empty()
    );
}

#[test]
fn a_greeting_spelled_in_latin_is_written_in_arabic() {
    let mut transcript = spelled_in_latin();
    let samples = vec![0.0; ms(11_000)];
    let mut decoded = Vec::new();
    recover(
        &samples,
        &mut transcript,
        Some(spelled_in_latin_speech()),
        |piece| {
            decoded.push(piece.len());
            // Alone, the greeting comes back in Arabic, the English as it was.
            Ok(if piece.len() == ms(6622) - ms(4194) {
                arabic_greeting()
            } else {
                run("Hello, my name is Sam.", vec![word(0, 400, "Hello,")])
            })
        },
    )
    .unwrap();
    assert_eq!(decoded.len(), 3);
    assert_eq!(
        transcript.text,
        "Hello, my name is Sam. Today we will be talking about السلام عليكم ورحمة الله وبركاته. How to get a lot of friends."
    );
    assert_eq!(transcript.segments[0].text, transcript.text);
    assert_eq!(transcript.segments[0].n_words, 23);
    let texts: Vec<&str> = transcript.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        texts[10..17],
        [
            "about",
            "السلام",
            "عليكم",
            "ورحمة",
            "الله",
            "وبركاته.",
            "How"
        ]
    );
    assert_eq!(
        (transcript.words[11].t0_ms, transcript.words[15].t1_ms),
        (4294, 6494)
    );
}

#[test]
fn a_latin_stretch_that_stays_latin_alone_keeps_the_runs_words() {
    let mut transcript = english_first();
    let before = transcript.clone();
    let samples = vec![0.0; ms(10_080)];
    // Every stretch is English; alone it spells "everyone" another way.
    let speech = vec![ms(60)..ms(2900), ms(8040)..ms(9900)];
    let mut decodes = 0;
    recover(&samples, &mut transcript, Some(speech), |_| {
        decodes += 1;
        Ok(run("Good morning, every one.", vec![word(0, 400, "Good")]))
    })
    .unwrap();
    assert_eq!(decodes, 2);
    assert_eq!(transcript, before);
}

#[test]
fn a_run_in_arabic_with_english_inside_decodes_nothing_again() {
    let mut transcript = run(
        "أنا اليوم فتحت pull request جديد عشان أصلح the login bug",
        vec![
            word(0, 1600, "أنا"),
            word(1600, 1700, "اليوم"),
            word(1700, 1800, "فتحت"),
            word(1800, 2400, "pull"),
            word(2400, 3000, "request"),
            word(3000, 3800, "جديد"),
            word(3800, 4600, "عشان"),
            word(4600, 5400, "أصلح"),
            word(5400, 5800, "the"),
            word(5800, 6200, "login"),
            word(6200, 6600, "bug"),
        ],
    );
    let samples = vec![0.0; ms(6600)];
    recover(
        &samples,
        &mut transcript,
        Some(one_span(ms(0)..ms(6600))),
        |_| panic!("a run in mixed scripts is decoded once"),
    )
    .unwrap();
}

#[test]
fn a_hole_inside_a_latin_stretch_is_recovered_and_the_stretch_left_alone() {
    let mut transcript = english_first();
    let samples = vec![0.0; ms(10_080)];
    // One unbroken stretch of speech: the hole is in the middle of it.
    let speech = one_span(ms(60)..ms(9900));
    let mut decodes = 0;
    recover(&samples, &mut transcript, Some(speech), |_| {
        decodes += 1;
        Ok(arabic_sentence())
    })
    .unwrap();
    assert_eq!(decodes, 1);
    assert_eq!(
        transcript.text,
        "Good morning, everyone. Thanks for joining the meeting. سنبدأ الآن بمراجعة الخطط الأسبوعية. Please share your updates after that."
    );
}
