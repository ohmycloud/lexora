use nsh_core::{Size, element::Root, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

fn start(width: f32, path: &std::path::Path) -> Headless {
    start_with_network(width, path, None)
}

fn start_with_network(
    width: f32,
    path: &std::path::Path,
    network: Option<std::sync::Arc<dyn nsh_engine::Network>>,
) -> Headless {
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
    if network.is_some() {
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    }
    config.network = network;
    let mut app = Headless::start(config).expect("NSH headless engine starts");
    app.first_render().expect("dictionary renders");
    app.wait_for("id:search")
        .expect("dictionary initialization finishes before interactions");
    app
}

#[test]
fn selection_toolbar_expands_on_hover_and_pin_preserves_the_word() {
    let dir = tempfile::tempdir().unwrap();
    let network = std::sync::Arc::new(nsh_testing::StubNetwork::default());
    let mut app = start_with_network(1280.0, dir.path(), Some(network.clone()));
    app.press("label:设置").unwrap();
    app.type_text("id:reading", "running").unwrap();
    app.press_key("mod+a").unwrap();
    app.wait_for("label:悬停查词").unwrap();
    assert!(app.window_state("selection-toolbar").unwrap().is_some());
    assert!(app.window_state("selection-translation").unwrap().is_none());
    app.hover("label:悬停查词").unwrap();
    app.wait_for("label:带入词典 · run").unwrap();
    app.wait_for("text:英汉互译").unwrap();
    app.hover("id:selection-definition-card").unwrap();
    app.wait(std::time::Duration::from_millis(450)).unwrap();
    assert!(app.window_state("selection-translation").unwrap().is_some());
    app.hover("id:reading").unwrap();
    app.wait_for_gone("label:固定释义浮窗", std::time::Duration::from_secs(2))
        .unwrap();
    assert!(app.window_state("selection-toolbar").unwrap().is_some());
    app.hover("label:悬停查词").unwrap();
    app.wait_for("label:固定释义浮窗").unwrap();
    let light = app
        .screen()
        .view_style("id:selection-definition-card")
        .unwrap()
        .unwrap()
        .background_color;
    app.press("label:切换主题").unwrap();
    let dark = app
        .screen()
        .view_style("id:selection-definition-card")
        .unwrap()
        .unwrap()
        .background_color;
    assert_ne!(light, dark, "the popup must follow the main theme");
    app.press("label:固定释义浮窗").unwrap();
    app.hover("id:reading").unwrap();
    app.type_text("id:reading", "context").unwrap();
    app.press_key("mod+a").unwrap();
    app.wait_for("label:取消固定释义浮窗").unwrap();
    assert!(app.screen().texts().contains(&"running"));
    assert!(network.requests().is_empty());
    app.press("label:更多取词选项").unwrap();
    app.choose_menu_item("更多设置").unwrap();
    app.wait_for("text:取词与划词翻译").unwrap();
    app.wait_for("label:返回全部设置").unwrap();
    assert!(app.window_state("selection-translation").unwrap().is_none());
    assert!(app.screen().input_text("id:search").unwrap().is_none());
    assert!(app.screen().input_text("id:server").unwrap().is_none());
    app.press("label:返回全部设置").unwrap();
    app.wait_for("id:server").unwrap();
}

#[test]
fn explicit_clipboard_lookup_opens_a_separate_panel_and_preserves_notes() {
    let dir = tempfile::tempdir().unwrap();
    let network = std::sync::Arc::new(nsh_testing::StubNetwork::default());
    let mut app = start_with_network(1280.0, dir.path(), Some(network.clone()));
    app.press("label:取词").unwrap();
    app.wait_for("id:captured-text").unwrap();
    app.type_text("id:captured-text", "running.").unwrap();
    app.press("label:查询本地词典").unwrap();
    app.wait_for("label:带入词典 · run").unwrap();
    app.press("label:关闭取词浮窗").unwrap();
    app.type_text("id:search", "run").unwrap();
    app.press("label:查看 run").unwrap();
    app.type_text("id:note", "未保存的私人笔记").unwrap();
    app.press("label:设置").unwrap();
    app.set_clipboard(Some("“running,”".into()));
    app.press("label:读取剪贴板并查词").unwrap();
    app.wait_for("label:带入词典 · run").unwrap();
    assert!(app.window_state("selection-translation").unwrap().is_some());
    assert_eq!(app.screen().clipboard(), Some("“running,”"));
    assert!(
        network.requests().is_empty(),
        "local capture must not use the network"
    );
    app.press("label:带入词典 · run").unwrap();
    app.wait_for("id:note").unwrap();
    assert_eq!(
        app.screen().input_text("id:search").unwrap(),
        Some("running")
    );
    assert_eq!(
        app.screen().input_text("id:note").unwrap(),
        Some("未保存的私人笔记")
    );
    app.press("label:设置").unwrap();
    app.set_clipboard(Some("鸟".repeat(2001)));
    app.press("label:读取剪贴板并查词").unwrap();
    app.wait_for("text:一次最多翻译 2000 个字符，请缩小选区。")
        .unwrap();
    app.press("label:关闭取词浮窗").unwrap();
    assert!(app.window_state("selection-translation").unwrap().is_none());
}

#[test]
fn reader_selection_uses_the_real_selection_event_and_explains_missing_service() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = start(390.0, dir.path());
    app.press("label:设置").unwrap();
    app.type_text("id:reading", "😀 Run this program.").unwrap();
    app.press_key("mod+a").unwrap();
    app.wait_for("label:悬停查词").unwrap();
    app.press("label:悬停查词").unwrap();
    app.wait_for("label:关闭取词浮窗").unwrap();
    assert!(app.screen().texts().contains(&"😀 Run this program."));
    app.press("label:联网翻译所选文字").unwrap();
    app.wait_for("text:整句翻译需要登录已配置翻译服务的服务器。可在设置中登录后重试。")
        .unwrap();
    app.press("label:关闭取词浮窗").unwrap();
    assert_eq!(
        app.screen().input_text("id:reading").unwrap(),
        Some("😀 Run this program.")
    );
}

#[test]
fn translation_is_explicit_and_old_responses_cannot_replace_a_new_target() {
    use nsh_testing::{StubNetwork, StubReply, StubResponse, StubRoute};
    use std::sync::{Arc, Mutex};
    fn response(value: serde_json::Value) -> StubResponse {
        let mut reply = StubResponse::default();
        reply.status = 200;
        reply.body = serde_json::to_vec(&value).unwrap();
        reply
    }
    fn take_reply(app: &mut Headless, pending: &Mutex<Vec<StubReply>>) -> StubReply {
        for _ in 0..100 {
            app.idle(std::time::Duration::from_millis(20)).unwrap();
            if let Some(reply) = pending.lock().unwrap().pop() {
                return reply;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("translation request did not reach the mock provider");
    }
    let pending = Arc::new(Mutex::new(Vec::<StubReply>::new()));
    let hold = pending.clone();
    let network = Arc::new(StubNetwork::new([
        (
            "POST https://translation.test/api/v1/auth/login".into(),
            StubRoute::from(response(
                serde_json::json!({"token":"fixture-token","account":{"id":"fixture-id","username":"fixture"}}),
            )),
        ),
        (
            "GET https://translation.test/api/v1/ai/provider".into(),
            StubRoute::from(response(
                serde_json::json!({"provider":"模拟翻译","model":"fixture-model","host":"translation.test"}),
            )),
        ),
        (
            "POST https://translation.test/api/v1/ai/translate".into(),
            StubRoute::Handler(Arc::new(move |_, reply| hold.lock().unwrap().push(reply))),
        ),
    ]));
    let dir = tempfile::tempdir().unwrap();
    let mut app = start_with_network(1280.0, dir.path(), Some(network.clone()));
    app.press("label:设置").unwrap();
    app.clear("id:server").unwrap();
    app.type_text("id:server", "https://translation.test")
        .unwrap();
    app.type_text("id:username", "fixture").unwrap();
    app.type_text("id:password", "fixture-password").unwrap();
    app.press("label:登录").unwrap();
    app.wait_for("text:已登录：fixture").unwrap();
    app.set_clipboard(Some("Run this program.".into()));
    app.press("label:读取剪贴板并查词").unwrap();
    app.wait_for("label:关闭取词浮窗").unwrap();
    assert_eq!(network.requests().len(), 2);
    app.press("label:联网翻译所选文字").unwrap();
    app.wait_for("text:正在翻译…").unwrap();
    let old = take_reply(&mut app, &pending);
    app.press("label:译为英语").unwrap();
    old.send(response(serde_json::json!({"generated":true,"provider":"模拟翻译","model":"fixture-model","text":"过期的中文结果"})));
    app.press("label:联网翻译所选文字").unwrap();
    app.wait_for("text:正在翻译…").unwrap();
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|s| s.contains("过期的中文结果"))
    );
    let current = take_reply(&mut app, &pending);
    let requests = network.requests();
    let nsh_core::platform::HttpBody::Bytes(body) = &requests.last().unwrap().body else {
        panic!("expected JSON body");
    };
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(body).unwrap(),
        serde_json::json!({"text":"Run this program.","target_language":"en"})
    );
    current.send(response(serde_json::json!({"generated":true,"provider":"模拟翻译","model":"fixture-model","text":"Run this program."})));
    app.wait_for("text:机器翻译 · 模拟翻译 · fixture-model")
        .unwrap();
    app.press("label:关闭取词浮窗").unwrap();
    app.set_clipboard(Some("language".into()));
    app.press("label:读取剪贴板并查词").unwrap();
    app.wait_for("label:带入词典 · language").unwrap();
    app.press("label:联网翻译所选文字").unwrap();
    app.wait_for("text:正在翻译…").unwrap();
    let closed = take_reply(&mut app, &pending);
    app.press("label:关闭取词浮窗").unwrap();
    closed.send(response(serde_json::json!({"generated":true,"provider":"模拟翻译","model":"fixture-model","text":"关闭后迟到的结果"})));
    app.press("label:词典").unwrap();
    assert!(app.window_state("selection-translation").unwrap().is_none());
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
