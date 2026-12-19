//! Lexora's pure Rust NSH interface, mounted by native hosts and the WebAssembly runner.

mod backend;
mod capture;
mod cloud;
mod files;
mod lookup;
mod model;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web_storage;

use nsh_core::{element::desktop::window as app_window, prelude::*};

/// The root component available to NSH's native and WebAssembly runners.
#[native_module("lexora/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// A local-first dictionary window with no account or network prerequisite.
#[component]
pub fn App() -> impl IntoElement {
    let content = move || {
        let recovery = signal(None::<lexora_learning::Backup>);
        let recovery_message = signal(String::new());
        let loaded = resource(
            || Some(()),
            |_, _| async { model::Model::new(backend::Backend::open().await?) },
        );
        dynamic(move || {
            if let Some(model) = loaded.get() {
                return ui::shell(model).into_element();
            }
            if let Some(error) = loaded.error() {
                return view()
                    .flex_1()
                    .p_8()
                    .gap_4()
                    .child(text("无法打开本地词典").text_size(px(24.0)))
                    .child(text(error))
                    .child(view().role(AccessibilityRole::Button).label("选择恢复备份").p_4().on_press(move ||{spawn(async move {match files::pick_backup().await {Ok(Some(json))=>match lexora_learning::Backup::from_json(&json) {Ok(backup)=>{recovery_message.set(format!("已校验：{} 个收藏，{} 次复习。原始资料将保留。",backup.collection.words.len(),backup.collection.reviews.len()));recovery.set(Some(backup));},Err(e)=>recovery_message.set(e.to_string())},Ok(None)=>{},Err(e)=>recovery_message.set(e)}});}).child(text("选择恢复备份")))
                    .child(text(move ||recovery_message.get()))
                    .child(when(move ||recovery.get().is_some(),move ||view().role(AccessibilityRole::Button).label("从已校验备份恢复").p_4().on_press(move ||{if let Some(backup)=recovery.get() {spawn(async move {match backend::recover(&backup).await {Ok(())=>{recovery.set(None);loaded.refetch();},Err(e)=>recovery_message.set(e)}});}}).child(text("从已校验备份恢复（保留原始资料）"))))
                    .child(text(
                        "现有数据已保留。请检查所选词库和存储权限，或从备份恢复。",
                    ))
                    .child(
                        view()
                            .role(AccessibilityRole::Button)
                            .label("重试打开")
                            .on_press(move || loaded.refetch())
                            .child(text("重试打开")),
                    )
                    .into_element();
            }
            view()
                .flex_1()
                .p_8()
                .child(text("正在打开本地词典与学习记录……"))
                .into_element()
        })
    };
    app_window()
        .id("main")
        .title("Lexora · 词间")
        .content(content)
}
