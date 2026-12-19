use lexora_dictionary::{definition_for_display, part_of_speech_label, simplify_chinese};
use lexora_domain::Lexeme;

#[test]
fn legacy_translation_blocks_render_once_in_simplified_chinese_without_changing_ids() {
    let entries: Vec<Lexeme> =
        serde_json::from_str(include_str!("fixtures/legacy-bird.json")).unwrap();
    for (entry, expected) in entries.iter().zip(["鸟", "捕禽人", "似鸟", "胶黐"]) {
        let original = serde_json::to_string(entry).unwrap();
        assert_eq!(
            definition_for_display(&entry.senses[0].definition_zh),
            expected
        );
        assert_eq!(serde_json::to_string(entry).unwrap(), original);
        assert_eq!(definition_for_display(expected), expected);
    }
    assert_eq!(part_of_speech_label("unknown"), "词性未标注");
    assert_eq!(part_of_speech_label("noun"), "名词");
    assert_eq!(
        simplify_chinese("醫院 · US / IPA / McDonald’s"),
        "医院 · US / IPA / McDonald’s"
    );
}

#[test]
fn wiki_structure_does_not_turn_headings_synonyms_or_quotations_into_definitions() {
    assert_eq!(
        definition_for_display(
            "MAC\n====翻译====\n翻譯\n* 简体中文：介质访问控制\n* 正體中文：介質訪問控制\n==英語==\nMAC\n====翻译====\n* 漢語：媒体访问控制"
        ),
        "介质访问控制；媒体访问控制"
    );
    assert_eq!(
        definition_for_display(
            "==== 名詞 ====\ncooking base (複數 cooking bases)\n# 湯底\n==== 同義詞 ====\n* soup base"
        ),
        "汤底"
    );
    assert_eq!(
        definition_for_display(
            "==== 動詞 ====\nbrawt\n# brought的視覺方言拼法。\n#*\n2014, Book\nQuoted text\n（請為本引文添加中文翻譯）"
        ),
        "brought的视觉方言拼法。"
    );
    assert_eq!(
        definition_for_display("word\n====翻译====\n翻譯"),
        "来源尚无可用释义"
    );
    assert_eq!(
        definition_for_display("Much; quite. Using very makes the adjective or adverb stronger."),
        "Much; quite. Using very makes the adjective or adverb stronger."
    );
}
