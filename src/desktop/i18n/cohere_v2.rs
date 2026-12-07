//! Cohere Transcribe 2 and 2 Nano picker blurbs and the Labs › Mixed-language
//! dictation card, kept beside
//! [`super::TRANSLATIONS`] so the main tables stay under the source cap.
//!
//! Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.

#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Cohere 2.0 in 14 languages, with auto-detect and word timing", ["Cohere 2.0 w 14 językach, z wykrywaniem języka i czasem słów", "Cohere 2.0，支持 14 种语言，含自动检测与词级时间戳", "14 言語対応の Cohere 2.0。自動検出と単語タイミング付き", "Cohere 2.0 in 14 Sprachen, mit Spracherkennung und Wortzeiten", "Cohere 2.0 en 14 idiomas, con detección automática y tiempos por palabra", "Cohere 2.0 для 14 мов, з автовизначенням і таймінгом слів"]),
    ("Smaller, faster Cohere 2.0 in 14 languages", ["Mniejszy, szybszy Cohere 2.0 w 14 językach", "更小、更快的 Cohere 2.0，支持 14 种语言", "より小さく高速な 14 言語対応 Cohere 2.0", "Kleineres, schnelleres Cohere 2.0 in 14 Sprachen", "Cohere 2.0 más pequeño y rápido en 14 idiomas", "Менша й швидша Cohere 2.0 для 14 мов"]),
    ("Mixed-language dictation", ["Dyktowanie w kilku językach", "混合语言听写", "複数言語の音声入力", "Gemischtsprachiges Diktat", "Dictado en varios idiomas", "Диктування кількома мовами"]),
    ("Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters", ["Cohere Transcribe 2 ponownie transkrybuje zdanie w Twoim drugim języku, które pominął lub zapisał literami łacińskimi", "Cohere Transcribe 2 会重新转写你另一种语言中被它漏掉或用拉丁字母拼写的句子", "Cohere Transcribe 2 が、もう一方の言語で飛ばした文やラテン文字で書いた文をもう一度文字起こしします", "Cohere Transcribe 2 transkribiert einen Satz in deiner anderen Sprache erneut, den es ausgelassen oder in lateinischen Buchstaben geschrieben hat", "Cohere Transcribe 2 vuelve a transcribir una frase en tu otro idioma que omitió o escribió con letras latinas", "Cohere Transcribe 2 повторно транскрибує речення вашою іншою мовою, пропущене або записане латиницею"]),
];

pub(super) const FRENCH: &[(&str, &str)] = &[
    (
        "Cohere 2.0 in 14 languages, with auto-detect and word timing",
        "Cohere 2.0 en 14 langues, avec détection auto et horodatage par mot",
    ),
    (
        "Smaller, faster Cohere 2.0 in 14 languages",
        "Cohere 2.0 plus petit et plus rapide en 14 langues",
    ),
    ("Mixed-language dictation", "Dictée multilingue"),
    (
        "Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters",
        "Cohere Transcribe 2 retranscrit une phrase dans votre autre langue qu'il a sautée ou écrite en lettres latines",
    ),
];

pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    (
        "Cohere 2.0 in 14 languages, with auto-detect and word timing",
        "Cohere 2.0 em 14 idiomas, com detecção automática e tempo por palavra",
    ),
    (
        "Smaller, faster Cohere 2.0 in 14 languages",
        "Cohere 2.0 menor e mais rápido em 14 idiomas",
    ),
    ("Mixed-language dictation", "Ditado em vários idiomas"),
    (
        "Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters",
        "O Cohere Transcribe 2 transcreve de novo uma frase no seu outro idioma que pulou ou escreveu em letras latinas",
    ),
];

pub(super) const RUSSIAN: &[(&str, &str)] = &[
    (
        "Cohere 2.0 in 14 languages, with auto-detect and word timing",
        "Cohere 2.0 на 14 языках, с автоопределением и таймингом слов",
    ),
    (
        "Smaller, faster Cohere 2.0 in 14 languages",
        "Более компактная и быстрая Cohere 2.0 на 14 языках",
    ),
    ("Mixed-language dictation", "Диктовка на нескольких языках"),
    (
        "Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters",
        "Cohere Transcribe 2 заново распознаёт предложение на вашем втором языке, пропущенное или записанное латиницей",
    ),
];

pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    (
        "Cohere 2.0 in 14 languages, with auto-detect and word timing",
        "Cohere 2.0 14 nyelven, automatikus felismeréssel és szóidőzítéssel",
    ),
    (
        "Smaller, faster Cohere 2.0 in 14 languages",
        "Kisebb, gyorsabb Cohere 2.0 14 nyelven",
    ),
    ("Mixed-language dictation", "Vegyes nyelvű diktálás"),
    (
        "Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters",
        "A Cohere Transcribe 2 újra leírja azt a mondatot a másik nyelveden, amelyet kihagyott vagy latin betűkkel írt le",
    ),
];

pub(super) const TURKISH: &[(&str, &str)] = &[
    (
        "Cohere 2.0 in 14 languages, with auto-detect and word timing",
        "14 dilde Cohere 2.0, otomatik dil algılama ve kelime zamanlamasıyla",
    ),
    (
        "Smaller, faster Cohere 2.0 in 14 languages",
        "14 dilde daha küçük ve daha hızlı Cohere 2.0",
    ),
    ("Mixed-language dictation", "Karma dilli dikte"),
    (
        "Cohere Transcribe 2 transcribes again a sentence in your other language it skipped or spelled in Latin letters",
        "Cohere Transcribe 2, diğer dilinizde atladığı veya Latin harfleriyle yazdığı bir cümleyi yeniden yazıya döker",
    ),
];
