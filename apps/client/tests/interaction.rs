use nsh_core::{Size, element::Root, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

fn start(width: f32, path: &std::path::Path) -> Headless {
    let fixture = path.join("dictionary-bundled-20261201-multi.sqlite");
    if !fixture.exists() {
        lexora_storage::DictionaryStore::install(
            &fixture,
            &lexora_dictionary::Dictionary::demo().unwrap(),
        )
        .unwrap();
    }
    let mut config = EngineConfig::new(Root::of::<lexora_client::App>());
    config.viewport = Size::new(px(width), px(900.0));
    config.data_dir = Some(path.to_owned());
    let mut app = Headless::start(config).expect("NSH headless engine starts");
    app.first_render().expect("dictionary renders");
    app.wait_for("id:search")
        .expect("dictionary initialization finishes before interactions");
    app
}

#[test]
fn search_save_context_and_reopen_the_real_ui() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut app = start(1280.0, dir.path());
        app.wait_for("text:serendipity").unwrap();
        app.type_text("id:search", "running").unwrap();
        app.press("label:查看 run").unwrap();
        app.wait_for("text:跑；运行；运作。").unwrap();
        app.type_text("id:note", "来自技术文档的笔记").unwrap();
        app.press("label:保存到生词本").unwrap();
        app.wait_for("text:已保存在本地生词本。").unwrap();
    }
    let mut app = start(1280.0, dir.path());
    app.press("label:生词本").unwrap();
    app.press("label:查看 run").unwrap();
    assert_eq!(
        app.screen().input_text("id:note").unwrap(),
        Some("来自技术文档的笔记")
    );
    app.press("label:移出生词本").unwrap();
    app.wait_for("text:已移出生词本。").unwrap();
}

#[test]
fn narrow_layout_opens_details_and_returns_to_results() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = start(390.0, dir.path());
    app.type_text("id:search", "very").unwrap();
    app.press("label:查看 very").unwrap();
    app.wait_for("text:正是那个；恰恰是这个（强调对象本身）。")
        .unwrap();
    app.press("label:收藏义项 2").unwrap();
    app.press("label:切换主题").unwrap();
    app.press("label:← 返回列表").unwrap();
    app.press("label:生词本").unwrap();
    app.press("label:查看 very").unwrap();
    app.wait_for("text:✓ 已收藏").unwrap();
}

#[test]
fn a_saved_meaning_can_be_reviewed_and_reopening_preserves_the_schedule() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut app = start(1280.0, dir.path());
        app.wait_for("text:serendipity").unwrap();
        app.press("label:收藏义项 1").unwrap();
        app.wait_for("text:已保存在本地生词本。").unwrap();
        app.press("label:复习").unwrap();
        app.press("label:显示释义").unwrap();
        app.press("label:记住了").unwrap();
        app.wait_for("text:评分已保存，下次复习时间已更新。")
            .unwrap();
        app.wait_for("text:本次待复习 0 个义项 · 累计完成 1 次")
            .unwrap();
    }
    let mut app = start(1280.0, dir.path());
    app.wait_for("text:serendipity").unwrap();
    app.press("label:复习").unwrap();
    app.wait_for("text:本次待复习 0 个义项 · 累计完成 1 次")
        .unwrap();
    app.press("label:设置").unwrap();
    app.wait_for("label:导出完整备份").unwrap();
}

#[test]
fn original_preview_meanings_still_review_after_installing_the_open_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    lexora_storage::DictionaryStore::install(
        &dir.path().join("dictionary-bundled-20261201-multi.sqlite"),
        &lexora_dictionary::Dictionary::bundled().unwrap(),
    )
    .unwrap();
    let book = lexora_storage::Wordbook::open(&dir.path().join("personal.sqlite")).unwrap();
    book.save(&lexora_domain::SavedWord {
        lexeme_id: "demo:language".into(),
        sense_id: lexora_dictionary::Dictionary::demo()
            .unwrap()
            .entry("demo:language")
            .unwrap()
            .senses[0]
            .id
            .clone(),
        note: "legacy note".into(),
        context: None,
        created_at: 100,
        updated_at: 100,
    })
    .unwrap();
    drop(book);
    let mut app = start(1280.0, dir.path());
    app.wait_for("text:serendipity").unwrap();
    app.press("label:复习").unwrap();
    app.wait_for("text:language").unwrap();
    app.press("label:显示释义").unwrap();
    app.press("label:记住了").unwrap();
    app.wait_for("text:评分已保存，下次复习时间已更新。")
        .unwrap();
}

#[test]
fn english_only_meanings_remain_visible_when_saving_and_reopening() {
    let dir = tempfile::tempdir().unwrap();
    lexora_storage::DictionaryStore::install(
        &dir.path().join("dictionary-bundled-20261201-multi.sqlite"),
        &lexora_dictionary::Dictionary::bundled().unwrap(),
    )
    .unwrap();
    {
        let mut app = start(1280.0, dir.path());
        app.type_text("id:search", "very").unwrap();
        app.press("label:查看 very").unwrap();
        app.wait_for("text:副词 · Much; quite. Using very makes the adjective or adverb stronger.")
            .unwrap();
        app.press("label:保存到生词本").unwrap();
        app.wait_for("text:已保存在本地生词本。").unwrap();
    }
    let mut app = start(1280.0, dir.path());
    app.press("label:生词本").unwrap();
    app.wait_for("text:Much; quite. Using very makes the adjective or adverb stronger.")
        .unwrap();
    app.press("label:查看 very").unwrap();
    app.wait_for("text:来源：简单英语维基词典 · 英语释义 · CC-BY-SA-4.0")
        .unwrap();
}

#[test]
fn legacy_dictionary_markup_is_clean_in_results_editor_saved_words_and_review() {
    let dir = tempfile::tempdir().unwrap();
    let mut package = lexora_dictionary::Dictionary::bundled()
        .unwrap()
        .package()
        .clone();
    let legacy: Vec<lexora_domain::Lexeme> = serde_json::from_str(include_str!(
        "../../../crates/lexora-dictionary/tests/fixtures/legacy-bird.json"
    ))
    .unwrap();
    package
        .entries
        .retain(|entry| !legacy.iter().any(|e| e.id == entry.id));
    package.entries.extend(legacy);
    lexora_storage::DictionaryStore::install(
        &dir.path().join("dictionary-bundled-20261201-multi.sqlite"),
        &lexora_dictionary::Dictionary::from_package(package).unwrap(),
    )
    .unwrap();
    let mut app = start(1280.0, dir.path());
    app.type_text("id:search", "bird").unwrap();
    app.wait_for("text:捕禽人").unwrap();
    app.wait_for("text:似鸟").unwrap();
    app.press("label:查看 bird-catcher").unwrap();
    app.wait_for("text:词性未标注 · 捕禽人").unwrap();
    for text in app.screen().texts() {
        assert!(
            !text.contains("====") && !text.contains("unknown") && !text.contains("翻譯"),
            "dirty UI text: {text}"
        );
    }
    app.press("label:查看来源详情 · 中文维基词典 · 英语")
        .unwrap();
    app.wait_for("text:来源原文与署名").unwrap();
    app.wait_for("text:bird-catcher\n====翻译====\n翻譯\n* 漢語：捕禽人")
        .unwrap();
    app.press("label:查看来源详情 · 中文维基词典 · 英语")
        .unwrap();
    app.press("label:保存到生词本").unwrap();
    app.press("label:生词本").unwrap();
    app.wait_for("text:捕禽人").unwrap();
    app.press("label:复习").unwrap();
    app.press("label:显示释义").unwrap();
    app.wait_for("text:捕禽人").unwrap();
    assert!(!app.screen().texts().iter().any(|s| s.contains("====")));
    let book = lexora_storage::Wordbook::open(&dir.path().join("personal.sqlite")).unwrap();
    assert_eq!(
        book.list().unwrap()[0].sense_id,
        "wikt:en:bird-catcher:aa26a1882f72aee19f8f73f4"
    );
    app.press("label:设置").unwrap();
    app.wait_for("label:导出完整备份").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("Wiktionary contributors"))
    );
    app.press("label:查看来源详情 · 中文维基词典 · 英语")
        .unwrap();
    assert!(
        app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("Chinese Wiktionary contributors"))
    );
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("Simple English Wiktionary contributors")),
        "expanding one source must not expand another source"
    );
    app.press("label:查看来源详情 · 中文维基词典 · 英语")
        .unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("Wiktionary contributors"))
    );
}

#[test]
fn navigation_has_consistent_backgrounds_and_settings_hide_search_and_english_credits() {
    for width in [390.0, 1280.0] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = start(width, dir.path());
        let dictionary_bg = app
            .screen()
            .view_style("label:词典")
            .unwrap()
            .unwrap()
            .background_color;
        let wordbook_bg = app
            .screen()
            .view_style("label:生词本")
            .unwrap()
            .unwrap()
            .background_color;
        let settings_bg = app
            .screen()
            .view_style("label:设置")
            .unwrap()
            .unwrap()
            .background_color;
        assert!(
            wordbook_bg.is_some(),
            "wordbook needs a background at width {width}"
        );
        assert_eq!(wordbook_bg, settings_bg);
        app.press("label:生词本").unwrap();
        assert_eq!(
            app.screen()
                .view_style("label:生词本")
                .unwrap()
                .unwrap()
                .background_color,
            dictionary_bg
        );
        app.press("label:设置").unwrap();
        app.wait_for("label:导出完整备份").unwrap();
        assert_eq!(app.screen().input_text("id:search").unwrap(), None);
        assert!(
            !app.screen()
                .texts()
                .iter()
                .any(|s| s.contains("YOUR LIBRARY"))
        );
        app.press("label:词典").unwrap();
        app.wait_for("id:search").unwrap();
        app.press("label:复习").unwrap();
        assert_eq!(app.screen().input_text("id:search").unwrap(), None);
    }
}

#[test]
fn failed_saves_keep_the_visible_draft_and_allow_retry_without_losing_notes() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut app = start(1280.0, dir.path());
        app.type_text("id:search", "run").unwrap();
        app.press("label:查看 run").unwrap();
        app.type_text("id:note", "已保存的中文笔记").unwrap();
        app.press("label:保存到生词本").unwrap();
        app.wait_for("text:已保存在本地生词本。").unwrap();

        let book = lexora_storage::Wordbook::open(&dir.path().join("personal.sqlite")).unwrap();
        let before = book.collection().unwrap();
        let original_replica = book.setting("sync.replica").unwrap().unwrap();
        let mut exhausted: lexora_sync::Replica = serde_json::from_str(&original_replica).unwrap();
        exhausted.clock = i64::MAX as u64;
        book.set_setting("sync.replica", &serde_json::to_string(&exhausted).unwrap())
            .unwrap();
        let pending = book.replica().unwrap();

        let draft = "已保存的中文笔记，失败后仍然保留的草稿";
        app.type_text("id:note", "，失败后仍然保留的草稿").unwrap();
        app.press("label:保存到生词本").unwrap();
        app.wait_for(
            "text:保存失败，草稿仍保留：invalid database: invalid sync data: clock exhausted",
        )
        .unwrap();
        assert_eq!(app.screen().input_text("id:note").unwrap(), Some(draft));
        assert_eq!(book.collection().unwrap(), before);
        assert_eq!(book.replica().unwrap(), pending);

        book.set_setting("sync.replica", &original_replica).unwrap();
        app.press("label:保存到生词本").unwrap();
        app.wait_for("text:已保存在本地生词本。").unwrap();
        assert_eq!(book.list().unwrap()[0].note, draft);
        assert_eq!(
            book.replica().unwrap().outbox.len(),
            pending.outbox.len() + 1
        );
    }
    let mut reopened = start(1280.0, dir.path());
    reopened.press("label:生词本").unwrap();
    reopened.press("label:查看 run").unwrap();
    assert_eq!(
        reopened.screen().input_text("id:note").unwrap(),
        Some("已保存的中文笔记，失败后仍然保留的草稿")
    );
}
