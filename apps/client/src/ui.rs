//! Paper, ink and forest: an adaptive reading interface built from NSH primitives.

use crate::model::{Model, Page};
use lexora_dictionary::{definition_for_display, part_of_speech_label, simplify_chinese};
use lexora_domain::{DictionarySource, Lexeme, MatchKind, Sense};
use lexora_learning::Rating;
use nsh_core::{element::input, prelude::*};

#[derive(Clone, Copy)]
struct Palette(Signal<bool>);
impl Palette {
    fn paper(self) -> Hsla {
        if self.0.get() {
            rgb(0x17231f).into()
        } else {
            rgb(0xf8f7f3).into()
        }
    }
    fn card(self) -> Hsla {
        if self.0.get() {
            rgb(0x1e2d27).into()
        } else {
            rgb(0xffffff).into()
        }
    }
    fn ink(self) -> Hsla {
        if self.0.get() {
            rgb(0xeeeede).into()
        } else {
            rgb(0x202621).into()
        }
    }
    fn muted(self) -> Hsla {
        if self.0.get() {
            rgb(0xa1b2a7).into()
        } else {
            rgb(0x59655d).into()
        }
    }
    fn line(self) -> Hsla {
        if self.0.get() {
            rgb(0x35463d).into()
        } else {
            rgb(0xe4e7df).into()
        }
    }
    fn sage(self) -> Hsla {
        if self.0.get() {
            rgb(0x314a3e).into()
        } else {
            rgb(0xe5eee8).into()
        }
    }
    fn green(self) -> Hsla {
        if self.0.get() {
            rgb(0xb3d6bd).into()
        } else {
            rgb(0x315f51).into()
        }
    }
}

fn caption(label: &str, p: Palette) -> AnyElement {
    text(label.to_owned())
        .text_size(px(11.0))
        .text_color(move || p.muted())
        .into_element()
}

fn primary_definition(sense: &Sense) -> String {
    if sense.definition_zh.is_empty() {
        definition_for_display(&sense.definition_en)
    } else {
        definition_for_display(&sense.definition_zh)
    }
}

fn source_name(source: &DictionarySource) -> String {
    if source.id == "simplewiktionary-en" {
        "简单英语维基词典 · 英语释义".to_owned()
    } else {
        simplify_chinese(&source.name)
    }
}

fn source_credit(source: &DictionarySource) -> &str {
    match source.id.as_str() {
        "zhwiktionary-en" => {
            "内容由中文维基词典贡献者编写，经 Tatu Ylonen 的 Wiktextract 工具与 Kaikki.org 提取。词间筛选英语条目，排除独立引用的例句和未核验录音，合并词头并生成义项标识。显示时清理残留页面标记、合并重复翻译并转换为简体；改编内容仍按 CC BY-SA 4.0 许可提供。每个词条保留原始页面与作者历史入口。"
        }
        "simplewiktionary-en" => {
            "内容由简单英语维基词典贡献者编写，经 Tatu Ylonen 的 Wiktextract 工具与 Kaikki.org 提取。词间选取缺少的 37 个常用词，合并词性并生成义项标识，不收录例句和录音。改编内容仍按 CC BY-SA 4.0 许可提供。每个词条保留原始页面与作者历史入口。"
        }
        _ => "原始署名、来源与许可见来源详情。",
    }
}

fn source_details(source: DictionarySource, p: Palette, original: Option<Lexeme>) -> AnyElement {
    let expanded = signal(false);
    let label = format!("查看来源详情 · {}", source_name(&source));
    view()
        .gap_3()
        .child(caption(match source.id.as_str() {
            "zhwiktionary-en" => "词条来自中文维基词典社区，按知识共享署名—相同方式共享 4.0 协议提供。释义以简体显示，原文、作者署名与处理说明见来源详情。",
            "simplewiktionary-en" => "补充释义来自简单英语维基词典社区，按知识共享署名—相同方式共享 4.0 协议提供。原文、作者署名与处理说明见来源详情。",
            _ => "原始署名、来源与许可见来源详情。",
        }, p))
        .child(action(&label, p, move || expanded.set(!expanded.get())))
        .child(when(
            move || expanded.get(),
            move || {
                let mut details = view()
                    .gap_3()
                    .child(caption(source_credit(&source), p))
                    .child(caption("来源原文与署名", p))
                    .child(caption(&source.name, p))
                    .child(caption(&source.attribution, p));
                if let Some(entry) = &original {
                    details = details.child(caption("原始义项文本", p));
                    for sense in &entry.senses {
                        details = details
                            .child(caption(&sense.part_of_speech, p))
                            .child(caption(&sense.definition_zh, p))
                            .child(caption(&sense.definition_en, p));
                    }
                }
                for (label, url) in [
                    ("打开数据来源", &source.url),
                    ("查看许可全文", &source.license_url),
                ] {
                    if !url.is_empty() {
                        let url = url.clone();
                        details = details.child(action(label, p, move || {
                            let url = url.clone();
                            spawn(async move {
                                open_url(url).await;
                            });
                        }));
                    }
                }
                details
            },
        ))
        .into_element()
}

fn navigation(model: Model, target: Page) -> AnyElement {
    let p = Palette(model.night);
    let current = model.page;
    let saved = model.saved;
    let label = match target {
        Page::Dictionary => "词典",
        Page::Wordbook => "生词本",
        Page::Review => "复习",
        Page::Settings => "设置",
    };
    view()
        .role(AccessibilityRole::Button)
        .label(label)
        .px_4()
        .py_3()
        .rounded_lg()
        .cursor_pointer()
        .bg(move || {
            if current.get() == target {
                p.green()
            } else {
                p.sage()
            }
        })
        .text_color(move || {
            if current.get() == target {
                p.paper()
            } else {
                p.green()
            }
        })
        .hover(|s| s.opacity(0.85))
        .active(|s| s.opacity(0.65))
        .focus_visible(move |s| s.border_2().border_color(p.green()))
        .on_press(move || {
            if target == Page::Review {
                model.refresh_learning();
            }
            if target == Page::Settings {
                model.capture_settings.set(false);
            }
            model.page.set(target);
            model.mobile_detail.set(false);
        })
        .child(
            text(move || {
                if target == Page::Wordbook {
                    format!("生词本 {}", saved.get().len())
                } else {
                    label.to_owned()
                }
            })
            .text_size(px(13.0)),
        )
        .into_element()
}

fn catalog_name(model: &Model) -> String {
    if model.backend.additional_sources().is_empty() {
        model.backend.source().name
    } else {
        "开放词库".to_owned()
    }
}

fn action(label: &str, p: Palette, on_press: impl Fn() + 'static) -> AnyElement {
    view()
        .role(AccessibilityRole::Button)
        .label(label.to_owned())
        .px_4()
        .py_3()
        .rounded_lg()
        .cursor_pointer()
        .bg(move || p.sage())
        .text_color(move || p.green())
        .hover(move |s| s.opacity(0.85))
        .active(|s| s.opacity(0.65))
        .focus_visible(move |s| s.border_2().border_color(p.green()))
        .on_press(on_press)
        .child(text(label.to_owned()).text_size(px(13.0)))
        .into_element()
}

pub(crate) fn shell(model: Model) -> impl IntoElement {
    crate::lookup::mount(&model);
    let popup = model.clone();
    let p = Palette(model.night);
    let layout = model.clone();
    let message = model.message;
    let page = model.page;
    let search = model.clone();
    let mobile_nav = model.clone();
    view()
        .flex_1()
        .p_safe_area()
        .bg(move || p.paper())
        .text_color(move || p.ink())
        .child(header(model.clone()))
        .child(when(
            move || matches!(page.get(), Page::Dictionary | Page::Wordbook),
            move || search_bar(search.clone()),
        ))
        .child(dynamic(move || {
            if layout.page.get() == Page::Review {
                return review_page(layout.clone());
            }
            if layout.page.get() == Page::Settings {
                return settings_page(layout.clone());
            }
            let mobile = window().width < px(720.0);
            let wide = window().width >= px(1120.0);
            if mobile {
                if layout.mobile_detail.get() {
                    let back = layout.mobile_detail;
                    view()
                        .flex_1()
                        .child(action("← 返回列表", p, move || back.set(false)))
                        .child(detail(layout.clone(), true))
                        .into_element()
                } else {
                    results(layout.clone()).into_element()
                }
            } else {
                view()
                    .flex_1()
                    .flex_row()
                    .child(
                        view()
                            .w(px(260.0))
                            .border_r_1()
                            .border_color(move || p.line())
                            .child(results(layout.clone())),
                    )
                    .child(detail(layout.clone(), !wide))
                    .child(wide.then(|| {
                        view()
                            .w(px(290.0))
                            .border_l_1()
                            .border_color(move || p.line())
                            .child(scroll().flex_1().child(editor(layout.clone())))
                    }))
                    .into_element()
            }
        }))
        .child(when(
            move || window().width < px(720.0),
            move || {
                view()
                    .flex_row()
                    .gap_1()
                    .px_3()
                    .py_3()
                    .border_t_1()
                    .border_color(move || p.line())
                    .children(
                        [
                            Page::Dictionary,
                            Page::Wordbook,
                            Page::Review,
                            Page::Settings,
                        ]
                        .map(|target| {
                            view()
                                .flex_1()
                                .child(navigation(mobile_nav.clone(), target))
                        }),
                    )
            },
        ))
        .child(
            view()
                .px_5()
                .py_2()
                .border_t_1()
                .border_color(move || p.line())
                .child(
                    text(move || {
                        let status = message.get();
                        if status.is_empty() {
                            "发现文字，理解语言。".to_owned()
                        } else {
                            status
                        }
                    })
                    .text_size(px(12.0))
                    .text_color(move || p.green()),
                ),
        )
        .child(lookup_window(popup))
}

const SEARCH_ICON: &str = r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 4.5 4.5"/>"#;
const MORE_ICON: &str = r#"<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>"#;
const PIN_ICON: &str = r#"<path d="m16 3 5 5-4 2-3 6-2-2-6 7 4-9-2-2 6-3Z"/>"#;
const CLOSE_ICON: &str = r#"<path d="m6 6 12 12M18 6 6 18"/>"#;

fn lookup_icon(
    label: &str,
    path: &str,
    p: Palette,
    press: impl Fn() + 'static,
) -> nsh_core::element::View {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    view()
        .role(AccessibilityRole::Button)
        .label(label.to_owned())
        .tooltip(text(label.to_owned()))
        .w(px(36.0))
        .h(px(36.0))
        .rounded_lg()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .window_drag(false)
        .text_color(move || p.green())
        .hover(move |s| s.bg(p.sage()))
        .focus_visible(move |s| s.border_2().border_color(p.green()))
        .on_press(press)
        .child(
            svg(nsh_core::element::ImageSrc::svg_markup(&markup))
                .w(px(19.0))
                .h(px(19.0)),
        )
}

fn lookup_more(model: Model) {
    use nsh_core::element::desktop::{self, MenuItem};
    if !os().is_desktop() {
        model.lookup.menu_open.set(!model.lookup.menu_open.get());
        return;
    }
    let settings = model.clone();
    let mut items = Vec::new();
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let toggle = model.clone();
        items.push(
            MenuItem::new("划词")
                .checked(model.lookup.automatic.get())
                .on_select(move || toggle.toggle_automatic_capture()),
        );
        items.push(MenuItem::separator());
    }
    items.push(MenuItem::new("更多设置").on_select(move || settings.open_capture_settings()));
    model.lookup.menu_open.set(true);
    let answer = desktop::popup_menu(items);
    spawn(async move {
        let _ = answer.await;
        model.lookup.menu_open.set(false);
        if !model.lookup.hovering.get() {
            model.lookup.pointer_leave();
        }
    });
}

fn inline_lookup_menu(model: Model, p: Palette) -> AnyElement {
    let open = model.lookup.menu_open;
    when(
        move || !os().is_desktop() && open.get(),
        move || {
            let settings = model.clone();
            view()
                .p_2()
                .rounded_lg()
                .bg(move || p.card())
                .border_1()
                .border_color(move || p.line())
                .child(action("更多设置", p, move || {
                    settings.open_capture_settings()
                }))
        },
    )
    .into_element()
}

fn selection_toolbar(model: Model) -> AnyElement {
    let p = Palette(model.night);
    let enter = model.lookup.clone();
    let leave = model.lookup.clone();
    let search = model.lookup.clone();
    let hover = model.lookup.clone();
    let more = model.clone();
    view()
        .test_id("selection-toolbar-card")
        .flex_row()
        .items_center()
        .justify_center()
        .gap_1()
        .p_1()
        .rounded_lg()
        .border_1()
        .border_color(move || p.line())
        .bg(move || p.paper())
        .text_color(move || p.green())
        .on_mouse_enter(move |_: &nsh_core::MouseEvent| enter.pointer_enter())
        .on_mouse_leave(move |_: &nsh_core::MouseEvent| leave.pointer_leave())
        .child(
            lookup_icon("悬停查词", SEARCH_ICON, p, move || search.expand())
                .on_mouse_enter(move |_: &nsh_core::MouseEvent| hover.expand()),
        )
        .child(view().w(px(1.0)).h(px(20.0)).bg(move || p.line()))
        .child(lookup_icon("更多取词选项", MORE_ICON, p, move || {
            lookup_more(more.clone())
        }))
        .child(inline_lookup_menu(model, p))
        .into_element()
}

fn lookup_window(model: Model) -> AnyElement {
    use crate::lookup::Surface;
    let surface = model.lookup.surface;
    if os().is_desktop() {
        use nsh_core::element::desktop;
        let toolbar_model = model.clone();
        let toolbar_close = model.clone();
        let detail_close = model.clone();
        let mut attributes = nsh_core::desktop::WindowAttributes::default();
        attributes.activate = Some(false);
        attributes.focusable = Some(true);
        attributes.close_on_blur = Some(false);
        attributes.close_on_escape = Some(true);
        attributes.frame = Some(nsh_core::desktop::WindowFrameStyle::None);
        attributes.resizable = Some(false);
        view()
            .child(
                desktop::window()
                    .id("selection-toolbar")
                    .kind(nsh_core::desktop::WindowKind::Popup)
                    .title("词间 · 划词工具条")
                    .default_size(size(px(88.0), px(46.0)))
                    .attributes(attributes.clone())
                    .open(move || surface.get().toolbar())
                    .on_open_change(move |event| {
                        if !event.open && toolbar_close.lookup.surface.get().toolbar() {
                            toolbar_close.lookup.close();
                        }
                    })
                    .content(move || {
                        *toolbar_model.lookup.toolbar.borrow_mut() =
                            Some(desktop::current_window());
                        toolbar_model.position_lookup_window();
                        selection_toolbar(toolbar_model.clone())
                    }),
            )
            .child(
                desktop::window()
                    .id("selection-translation")
                    .kind(nsh_core::desktop::WindowKind::Panel)
                    .title("词间 · 英汉互译")
                    .default_size(size(px(420.0), px(460.0)))
                    .attributes(attributes)
                    .open(move || surface.get().detail())
                    .on_open_change(move |event| {
                        if !event.open && detail_close.lookup.surface.get().detail() {
                            detail_close.lookup.close();
                        }
                    })
                    .content(move || {
                        let window = desktop::current_window();
                        *model.lookup.popup.borrow_mut() = Some(window.clone());
                        let editor = untracked(|| surface.get()) == Surface::Editor;
                        let resize = window.clone();
                        effect(move || {
                            resize.set_bounds(nsh_core::desktop::WindowFrame {
                                width: Some(px(420.0)),
                                height: Some(px(if surface.get() == Surface::Editor {
                                    620.0
                                } else {
                                    460.0
                                })),
                                ..Default::default()
                            });
                        });
                        model.position_lookup_window();
                        if editor {
                            window.focus();
                        }
                        lookup_card(model.clone())
                    }),
            )
            .into_element()
    } else {
        let toolbar_model = model.clone();
        when(
            move || surface.get() != Surface::Hidden,
            move || {
                let detail_model = model.clone();
                let toolbar_model = toolbar_model.clone();
                overlay()
                    .absolute()
                    .inset_0()
                    .p_4()
                    .justify_end()
                    .items_center()
                    .child(
                        view()
                            .w_full()
                            .max_w(px(420.0))
                            .gap_2()
                            .child(when(
                                move || surface.get().detail(),
                                move || {
                                    view()
                                        .h(px(560.0))
                                        .max_h(window().height - px(100.0))
                                        .child(lookup_card(detail_model.clone()))
                                },
                            ))
                            .child(when(
                                move || surface.get().toolbar(),
                                move || selection_toolbar(toolbar_model.clone()),
                            )),
                    )
            },
        )
        .into_element()
    }
}

fn lookup_card(model: Model) -> AnyElement {
    use crate::lookup::{Surface, Target, Translation};
    let p = Palette(model.night);
    let close = model.lookup.clone();
    let enter = model.lookup.clone();
    let leave = model.lookup.clone();
    let pinned = model.lookup.clone();
    let more = model.clone();
    let surface = model.lookup.surface;
    let query = model.lookup.query;
    let changed = model.lookup.clone();
    let lookup = model.clone();
    let submit = model.clone();
    let state = model.clone();
    view()
        .test_id("selection-definition-card")
        .flex_1()
        .min_h_0()
        .rounded_xl()
        .border_1()
        .border_color(move || p.line())
        .p_4()
        .gap_3()
        .bg(move || p.paper())
        .text_color(move || p.ink())
        .on_mouse_enter(move |_: &nsh_core::MouseEvent| enter.pointer_enter())
        .on_mouse_leave(move |_: &nsh_core::MouseEvent| leave.pointer_leave())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .window_drag(true)
                .child(
                    text("词间")
                        .text_size(px(16.0))
                        .text_color(move || p.green()),
                )
                .child(
                    text("英汉互译")
                        .text_size(px(12.0))
                        .text_color(move || p.muted()),
                )
                .child(view().flex_1())
                .child(dynamic(move || {
                    let pinned = pinned.clone();
                    let label = if surface.get() == Surface::Pinned {
                        "取消固定释义浮窗"
                    } else {
                        "固定释义浮窗"
                    };
                    lookup_icon(label, PIN_ICON, p, move || pinned.toggle_pin())
                        .bg(move || {
                            if surface.get() == Surface::Pinned {
                                p.sage()
                            } else {
                                p.paper()
                            }
                        })
                        .into_element()
                }))
                .child(lookup_icon("更多取词选项", MORE_ICON, p, move || {
                    lookup_more(more.clone())
                }))
                .child(lookup_icon(
                    "关闭取词浮窗",
                    CLOSE_ICON,
                    p,
                    move || close.close(),
                )),
        )
        .child(inline_lookup_menu(model.clone(), p))
        .child(when(
            move || surface.get() == Surface::Editor,
            move || {
                let changed = changed.clone();
                let lookup = lookup.clone();
                let submit = submit.clone();
                view()
                    .gap_2()
                    .child(
                        input()
                            .label("取词文字")
                            .auto_correct(false)
                            .auto_capitalize(AutoCapitalize::None)
                            .test_id("captured-text")
                            .multiline(true)
                            .h(px(64.0))
                            .p_3()
                            .rounded_lg()
                            .bg(move || p.card())
                            .value(move || query.get())
                            .on_change(move |value: &str| {
                                changed.invalidate();
                                query.set(
                                    value.chars().take(crate::capture::MAX_CHARS + 1).collect(),
                                );
                                changed.result.set(None);
                            })
                            .on_submit(move |_: &str| {
                                submit.show_lookup(&query.get(), crate::capture::Origin::Manual)
                            }),
                    )
                    .child(action("查询本地词典", p, move || {
                        lookup.show_lookup(&query.get(), crate::capture::Origin::Manual)
                    }))
            },
        ))
        .child(when(
            move || surface.get() != Surface::Editor,
            move || {
                text(move || query.get())
                    .text_size(px(26.0))
                    .selectable(true)
            },
        ))
        .child(scroll().flex_1().child(dynamic(move || {
            let Some(result) = state.lookup.result.get() else {
                return caption("编辑后点击查询，或点击联网翻译。", p);
            };
            let mut body = view().gap_3().child(caption(result.origin.label(), p));
            if let Some(error) = result.local_error {
                body = body.child(text(error));
            } else if result.entries.is_empty() {
                body = body.child(caption("本地词库未收录该词或整句，可主动使用联网翻译。", p));
            }
            match result.translation {
                Translation::Idle => {}
                Translation::Loading => {
                    body = body.child(text("正在翻译…"));
                }
                Translation::Ready(translated) => {
                    body = body
                        .child(caption(
                            &format!("机器翻译 · {} · {}", translated.provider, translated.model),
                            p,
                        ))
                        .child(text(translated.text).selectable(true));
                }
                Translation::Failed(error) => {
                    body = body.child(text(error));
                }
            }
            let multiple = result.entries.len() > 1;
            for entry in result.entries {
                let choose = state.clone();
                let id = entry.id.clone();
                let mut card = view().p_3().gap_2().bg(move || p.card());
                if surface.get() == Surface::Editor || multiple || entry.headword != result.text {
                    card = card.child(text(entry.headword.clone()).text_size(px(22.0)));
                }
                for sense in entry.senses.iter().take(3) {
                    card = card.child(text(format!(
                        "{} · {}",
                        part_of_speech_label(&sense.part_of_speech),
                        primary_definition(sense)
                    )));
                }
                let source = state.backend.entry_source(&entry);
                card = card.child(caption(
                    &format!("{} · {}", source_name(&source), source.license),
                    p,
                ));
                body = body.child(card.child(action(
                    &format!("带入词典 · {}", entry.headword),
                    p,
                    move || choose.use_lookup_entry(&id),
                )));
            }
            body.into_element()
        })))
        .child({
            let chinese = model.clone();
            let english = model.clone();
            let translate = model.clone();
            let settings = model.clone();
            let result = model.lookup.result;
            let session = model.session;
            view()
                .gap_2()
                .child(
                    text(move || {
                        if result.get().is_none_or(|r| r.target == Target::Chinese) {
                            "目标语言：简体中文"
                        } else {
                            "目标语言：英语"
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(move || p.muted()),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(action("译为中文", p, move || {
                            chinese.change_translation_target(Target::Chinese)
                        }))
                        .child(action("译为英语", p, move || {
                            english.change_translation_target(Target::English)
                        })),
                )
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(action("联网翻译所选文字", p, move || {
                            translate.translate_selection()
                        }))
                        .child(when(
                            move || session.get().is_none(),
                            move || {
                                let settings = settings.clone();
                                action("设置翻译服务与登录", p, move || {
                                    settings.lookup_settings()
                                })
                            },
                        )),
                )
                .child(caption(
                    "仅点击翻译时发送以上文字，不附带私人笔记或周围文档。",
                    p,
                ))
        })
        .into_element()
}

fn header(model: Model) -> impl IntoElement {
    let p = Palette(model.night);
    let toggle = model.clone();
    let capture = model.clone();
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_5()
        .py_4()
        .border_b_1()
        .border_color(move || p.line())
        .child(
            view()
                .w(px(36.0))
                .h(px(36.0))
                .rounded_lg()
                .bg(rgb(0x315f51))
                .items_center()
                .justify_center()
                .child(
                    text("L")
                        .font_family("Georgia")
                        .text_size(px(25.0))
                        .text_color(rgb(0xf8f7f3)),
                ),
        )
        .child(text("Lexora").font_family("Georgia").text_size(px(26.0)))
        .child(
            text("词间")
                .text_size(px(13.0))
                .text_color(move || p.muted()),
        )
        .child(view().flex_1())
        .child(when(
            move || window().width >= px(720.0),
            move || {
                view().flex_row().items_center().gap_3().children(
                    [
                        Page::Dictionary,
                        Page::Wordbook,
                        Page::Review,
                        Page::Settings,
                    ]
                    .map(|target| navigation(model.clone(), target)),
                )
            },
        ))
        .child(action("取词", p, move || capture.open_lookup()))
        .child(
            view()
                .role(AccessibilityRole::Button)
                .label("切换主题")
                .cursor_pointer()
                .p_3()
                .on_press(move || toggle.toggle_theme())
                .child(text(move || if p.0.get() { "☀" } else { "◐" }).text_size(px(22.0))),
        )
}

fn search_bar(model: Model) -> impl IntoElement {
    let p = Palette(model.night);
    let change = model.clone();
    let submit = model.clone();
    let query = model.query;
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_5()
        .py_4()
        .border_b_1()
        .border_color(move || p.line())
        .child(text("⌕").text_size(px(26.0)).text_color(move || p.green()))
        .child(
            input()
                .test_id("search")
                .label("搜索单词或中文释义")
                .flex_1()
                .h(px(44.0))
                .px_4()
                .rounded_lg()
                .bg(move || p.card())
                .text_color(move || p.ink())
                .placeholder_color(move || p.muted())
                .text_size(px(15.0))
                .placeholder("搜索单词或中文释义，例如 running、语境")
                .auto_correct(false)
                .auto_capitalize(AutoCapitalize::None)
                .value(move || query.get())
                .on_change(move |value: &str| change.search(value))
                .on_submit(move |_: &str| {
                    if let Some(hit) = submit.hits.get().first() {
                        submit.select(&hit.lexeme_id);
                    }
                }),
        )
        .child(when(
            move || window().width >= px(900.0),
            move || caption(model.backend.status(), p),
        ))
}

fn results(model: Model) -> impl IntoElement {
    let p = Palette(model.night);
    let list = model.clone();
    let title = model.page;
    view()
        .flex_1()
        .bg(move || p.paper())
        .child(
            view()
                .px_5()
                .pt_5()
                .pb_3()
                .gap_2()
                .child(
                    text(move || {
                        if title.get() == Page::Dictionary {
                            "探索词语"
                        } else {
                            "我的生词本"
                        }
                    })
                    .text_size(px(17.0)),
                )
                .child(caption("一个词，一种新的看见。", p)),
        )
        .child(scroll().flex_1().child(dynamic(move || {
            let mut rows = Vec::new();
            if list.page.get() == Page::Wordbook {
                let query = lexora_dictionary::normalize(&list.query.get());
                for word in list.saved.get() {
                    if let Ok(Some(entry)) = list.backend.meaning(&word.lexeme_id, &word.sense_id) {
                        let sense = entry.senses.iter().find(|s| s.id == word.sense_id);
                        if let Some(sense) = sense {
                            if !query.is_empty()
                                && !lexora_dictionary::normalize(&entry.headword).contains(&query)
                                && !lexora_dictionary::normalize_translation(&primary_definition(
                                    sense,
                                ))
                                .contains(&lexora_dictionary::normalize_translation(&query))
                            {
                                continue;
                            }
                            let select = list.clone();
                            let id = entry.id.clone();
                            let sense_id = word.sense_id.clone();
                            rows.push(result_row(
                                &entry.headword,
                                &primary_definition(sense),
                                "已收藏义项",
                                p,
                                move || {
                                    select.select_meaning(&id, &sense_id);
                                },
                            ));
                        }
                    }
                }
            } else {
                for hit in list.hits.get() {
                    let label = match hit.kind {
                        MatchKind::Exact => "精确匹配",
                        MatchKind::Inflection => "原形 · 词形变化",
                        MatchKind::Suggestion => "你可能在找",
                        MatchKind::Translation => "中文释义",
                        MatchKind::Prefix => "词条",
                    };
                    let select = list.clone();
                    rows.push(result_row(
                        &hit.headword,
                        &hit.summary,
                        label,
                        p,
                        move || select.select(&hit.lexeme_id),
                    ));
                }
            }
            if rows.is_empty() {
                rows.push(view().p_5().gap_3().child(text("这里还没有词语").text_size(px(18.0)))
                    .child(text(if list.page.get() == Page::Wordbook {
                        "在词条中收藏一个义项，连同语境一起留下。也可以清空搜索查看全部收藏。"
                    } else { "试试更短的前缀或其他释义。可在词库管理中查看当前来源与收词规模。" })
                        .text_size(px(13.0)).text_color(move || p.muted())).into_element());
            }
            view().gap_1().px_3().pb_5().children(rows)
        })))
        .child(
            view()
                .p_5()
                .gap_2()
                .border_t_1()
                .border_color(move || p.line())
                .child(caption(
                    &format!("{} · {} 词", catalog_name(&model), model.backend.count()),
                    p,
                ))
                .child(caption(
                    &format!(
                        "{} · {}",
                        model.backend.source().version,
                        model.backend.source().license
                    ),
                    p,
                )),
        )
}

fn result_row(
    word: &str,
    meaning: &str,
    label: &str,
    p: Palette,
    on_press: impl Fn() + 'static,
) -> AnyElement {
    view()
        .role(AccessibilityRole::Button)
        .label(format!("查看 {word}"))
        .cursor_pointer()
        .p_4()
        .gap_2()
        .rounded_lg()
        .hover(move |s| s.bg(p.sage()))
        .on_press(on_press)
        .child(
            text(word.to_owned())
                .font_family("Georgia")
                .text_size(px(22.0)),
        )
        .child(
            text(definition_for_display(meaning))
                .text_size(px(12.0))
                .text_color(move || p.muted()),
        )
        .child(caption(label, p))
        .into_element()
}

fn detail(model: Model, inline_editor: bool) -> AnyElement {
    let p = Palette(model.night);
    scroll()
        .flex_1()
        .bg(move || p.card())
        .child(dynamic(move || {
            let Some(entry) = model.selected.get() else {
                return view()
                    .p_8()
                    .child(text("选择一个词语，开始探索。"))
                    .into_element();
            };
            let mobile = window().width < px(720.0);
            view()
                .p(if mobile { px(24.0) } else { px(44.0) })
                .gap_6()
                .child(caption("词与世界", p))
                .child(
                    view()
                        .gap_3()
                        .child(
                            text(entry.headword.clone())
                                .font_family("Georgia")
                                .text_size(if mobile { px(36.0) } else { px(52.0) })
                                .text_color(move || p.ink()),
                        )
                        .child(
                            text(entry.ipa.clone())
                                .text_size(px(15.0))
                                .text_color(move || p.muted()),
                        ),
                )
                .child(
                    entry
                        .pronunciations
                        .is_empty()
                        .then(|| caption("此词暂无已核验许可的发音录音", p)),
                )
                .children(entry.pronunciations.iter().map(|recording| {
                    let play = model.clone();
                    let url = recording.url.clone();
                    view()
                        .gap_2()
                        .child(action(
                            &format!("播放发音 · {} · 联网", recording.label),
                            p,
                            move || play.play(url.clone()),
                        ))
                        .child(caption(
                            &format!("{} · {}", recording.license, recording.attribution),
                            p,
                        ))
                }))
                .child(entry.ipa.is_empty().then(|| caption("来源尚未提供 IPA", p)))
                .children(
                    entry
                        .senses
                        .iter()
                        .enumerate()
                        .map(|(index, sense)| sense_block(model.clone(), sense, index)),
                )
                .child(entry.etymology.as_ref().map(|origin| {
                    view()
                        .gap_3()
                        .pt_5()
                        .border_t_1()
                        .border_color(move || p.line())
                        .child(caption("词源", p))
                        .child(
                            text(simplify_chinese(origin))
                                .text_size(px(14.0))
                                .text_color(move || p.muted()),
                        )
                }))
                .child(related(model.clone(), &entry))
                .child(
                    view()
                        .pt_5()
                        .gap_2()
                        .border_t_1()
                        .border_color(move || p.line())
                        .child(caption(
                            &format!(
                                "来源：{} · {}",
                                source_name(&model.backend.entry_source(&entry)),
                                model.backend.entry_source(&entry).license
                            ),
                            p,
                        ))
                        .child(source_details(
                            model.backend.entry_source(&entry),
                            p,
                            Some(entry.clone()),
                        ))
                        .child((!entry.original_url.is_empty()).then(|| {
                            let url = entry.original_url.clone();
                            action("原始词条与作者历史", p, move || {
                                let url = url.clone();
                                spawn(async move {
                                    open_url(url).await;
                                });
                            })
                        })),
                )
                .child(inline_editor.then(|| editor(model.clone())))
                .into_element()
        }))
        .into_element()
}

fn sense_block(model: Model, sense: &Sense, index: usize) -> AnyElement {
    let p = Palette(model.night);
    let id = sense.id.clone();
    let id_for_label = id.clone();
    let saved = model.saved;
    let save = model.clone();
    let active = model.sense;
    let editor_id = id.clone();
    view()
        .gap_4()
        .pt_5()
        .border_t_1()
        .border_color(move || p.line())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(format!("{:02}", index + 1))
                        .font_family("Georgia")
                        .text_size(px(19.0))
                        .text_color(move || p.green()),
                )
                .child(
                    text(part_of_speech_label(&sense.part_of_speech))
                        .text_size(px(13.0))
                        .text_color(move || p.muted()),
                )
                .child(view().flex_1())
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .label(format!("收藏义项 {}", index + 1))
                        .cursor_pointer()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(move || p.sage())
                        .on_press(move || {
                            save.sense.set(id.clone());
                            if !save.is_saved(&id) {
                                save.save();
                            }
                        })
                        .child(
                            text(move || {
                                if saved.get().iter().any(|w| w.sense_id == id_for_label) {
                                    "✓ 已收藏"
                                } else {
                                    "+ 收藏义项"
                                }
                            })
                            .text_size(px(12.0))
                            .text_color(move || p.green()),
                        ),
                ),
        )
        .child(
            text(definition_for_display(&sense.definition_zh))
                .text_size(px(19.0))
                .text_color(move || p.ink()),
        )
        .child(
            text(definition_for_display(&sense.definition_en))
                .text_size(px(15.0))
                .text_color(move || p.muted()),
        )
        .children(sense.examples.iter().map(|example| {
            view()
                .p_5()
                .gap_3()
                .rounded_lg()
                .bg(move || p.paper())
                .child(caption("在语境中", p))
                .child(
                    text(example.en.clone())
                        .font_family("Georgia")
                        .text_size(px(19.0)),
                )
                .child(
                    text(simplify_chinese(&example.zh))
                        .text_size(px(13.0))
                        .text_color(move || p.muted()),
                )
        }))
        .child(sense.usage.as_ref().map(|usage| {
            text(simplify_chinese(usage))
                .text_size(px(13.0))
                .text_color(move || p.muted())
        }))
        .child(action(
            "记录这个义项的语境与笔记 →",
            p,
            move || active.set(editor_id.clone()),
        ))
        .into_element()
}

fn related(model: Model, entry: &Lexeme) -> AnyElement {
    let p = Palette(model.night);
    view()
        .gap_3()
        .pt_4()
        .child(caption("词语之间", p))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .children(entry.related.iter().map(|word| {
                    let select = model.clone();
                    let word = word.clone();
                    action(&word.clone(), p, move || {
                        select.search(&word);
                        if let Some(hit) = select.hits.get().first() {
                            select.select(&hit.lexeme_id);
                        }
                    })
                })),
        )
        .into_element()
}

fn editor(model: Model) -> AnyElement {
    let p = Palette(model.night);
    let provider = model.provider;
    let ai = model.ai;
    let explain = model.clone();
    let sense = model.sense;
    let pending = model.drafts;
    let title_model = model.clone();
    let note_value = model.clone();
    let note_change = model.clone();
    let context_value = model.clone();
    let context_change = model.clone();
    let source_value = model.clone();
    let source_change = model.clone();
    let save = model.clone();
    let remove = model.clone();
    view()
        .p_5()
        .gap_4()
        .bg(move || p.paper())
        .child(caption("我的语境", p))
        .child(
            text(move || {
                title_model
                    .selected
                    .get()
                    .and_then(|e| e.senses.into_iter().find(|s| s.id == sense.get()))
                    .map(|s| format!("{} · {}", part_of_speech_label(&s.part_of_speech), primary_definition(&s)))
                    .unwrap_or_default()
            })
            .text_size(px(15.0))
            .text_color(move || p.green()),
        )
        .child(caption("把词语放回你自己的句子里。", p))
        .child(caption("原始语境", p))
        .child(
            input()
                .test_id("context")
                .label("原始语境")
                .multiline(true)
                .min_h(px(105.0))
                .p_3()
                .rounded_lg()
                .bg(move || p.card())
                .text_color(move || p.ink())
                .text_size(px(14.0))
                .value(move || context_value.draft().sentence)
                .on_change(move |value: &str| {
                    context_change.edit(|draft| draft.sentence = value.to_owned())
                }),
        )
        .child(caption("来源（可选）", p))
        .child(
            input()
                .test_id("source")
                .label("语境来源")
                .p_3()
                .rounded_lg()
                .bg(move || p.card())
                .text_color(move || p.ink())
                .text_size(px(13.0))
                .placeholder("书名、文章或链接")
                .value(move || source_value.draft().source)
                .on_change(move |value: &str| {
                    source_change.edit(|draft| draft.source = value.to_owned())
                }),
        )
        .child(caption("我的笔记", p))
        .child(
            input()
                .test_id("note")
                .label("我的笔记")
                .multiline(true)
                .min_h(px(105.0))
                .p_3()
                .rounded_lg()
                .bg(move || p.card())
                .text_color(move || p.ink())
                .text_size(px(14.0))
                .placeholder("记下你的理解……")
                .value(move || note_value.draft().note)
                .on_change(move |value: &str| {
                    note_change.edit(|draft| draft.note = value.to_owned())
                }),
        )
        .child(
            text(move || {
                if pending.get().contains_key(&sense.get()) {
                    "有未保存的修改"
                } else {
                    "收藏按义项保存，包含语境与笔记。"
                }
            })
            .text_size(px(11.0))
            .text_color(move || p.muted()),
        )
        .child(action("保存到生词本", p, move || save.save()))
        .child(when(
            move || model.is_saved(&sense.get()),
            move || {
                let remove = remove.clone();
                action("移出生词本", p, move || remove.remove())
            },
        ))
        .child(caption("草稿在本次会话中保留；点击保存后持久化。", p))
        .child(caption("可选 AI：点击后将当前词、释义和语境发给你登录的服务器及其 Provider。生成内容可能出错，不会改写词典或笔记。",p))
        .child(text(move ||provider.get()).text_size(px(11.0)).text_color(move ||p.muted()))
        .child(action("发送当前语境并生成 AI 讲解",p,{let explain=explain.clone();move ||explain.explain()}))
        .child(text(move ||ai.get()).text_size(px(14.0)))
        .into_element()
}

fn review_page(model: Model) -> AnyElement {
    let p = Palette(model.night);
    let state = model.clone();
    scroll()
        .flex_1()
        .bg(move || p.card())
        .child(dynamic(move || {
            let mut body = view()
                .p_6()
                .gap_5()
                .max_w(px(850.0))
                .child(caption("语境复习", p))
                .child(text("让词语再次相遇").text_size(px(30.0)))
                .child(
                    text(format!(
                        "本次待复习 {} 个义项 · 累计完成 {} 次",
                        state.due.get().len(),
                        state.review_count.get()
                    ))
                    .text_color(move || p.muted()),
                );
            let Some(card) = state.due.get().first().cloned() else {
                return body
                    .child(text("今天的待复习已完成。收藏新义项后，它会在这里出现。"))
                    .child(caption(
                        "按实际掌握程度评分；记忆模型采用 FSRS-7，默认期望保持率 90%。",
                        p,
                    ))
                    .into_element();
            };
            let entry = state.backend.entry(&card.lexeme_id).ok().flatten();
            let snapshot = state.backend.snapshot(&card.lexeme_id).ok().flatten();
            let entry = entry
                .filter(|e| e.senses.iter().any(|s| s.id == card.sense_id))
                .or(snapshot);
            let Some(entry) = entry else {
                return body
                    .child(text(
                        "当前义项来源尚未安装，也没有可用快照。请恢复对应词库或备份。",
                    ))
                    .child(caption(&card.lexeme_id, p))
                    .child(action("稍后恢复，先复习下一项", p, {
                        let due = state.due;
                        move || {
                            due.update(|cards| {
                                if !cards.is_empty() {
                                    cards.remove(0);
                                }
                            })
                        }
                    }))
                    .into_element();
            };
            let sense = entry.senses.iter().find(|s| s.id == card.sense_id).cloned();
            body = body
                .child(
                    text(entry.headword)
                        .font_family("Georgia")
                        .text_size(px(42.0)),
                )
                .child(text(entry.ipa).text_color(move || p.muted()));
            if let Some(word) = state
                .saved
                .get()
                .iter()
                .find(|w| w.lexeme_id == card.lexeme_id && w.sense_id == card.sense_id)
                && let Some(context) = &word.context
            {
                body = body.child(
                    view()
                        .p_5()
                        .rounded_lg()
                        .bg(move || p.paper())
                        .gap_2()
                        .child(caption("你保存的语境", p))
                        .child(text(context.sentence.clone()).text_size(px(18.0))),
                );
            }
            if !state.revealed.get() {
                let reveal = state.revealed;
                return body
                    .child(action("显示释义", p, move || reveal.set(true)))
                    .into_element();
            }
            if let Some(sense) = sense {
                body = body
                    .child(caption(part_of_speech_label(&sense.part_of_speech), p))
                    .child(text(definition_for_display(&sense.definition_zh)).text_size(px(22.0)))
                    .child(text(definition_for_display(&sense.definition_en)).text_size(px(16.0)));
            }
            let mut buttons = view().flex_row().flex_wrap().gap_3();
            for (label, rating) in [
                ("忘记了 · 1 分钟", Rating::Again),
                ("困难", Rating::Hard),
                ("记住了", Rating::Good),
                ("很容易", Rating::Easy),
            ] {
                let rate = state.clone();
                buttons = buttons.child(action(label, p, move || rate.rate(rating)));
            }
            body.child(buttons)
                .child(caption(
                    "评分写入本机后才会切换下一张卡片。离线时也能完成复习。",
                    p,
                ))
                .into_element()
        }))
        .into_element()
}

fn settings_page(model: Model) -> AnyElement {
    let p = Palette(model.night);
    if model.capture_settings.get() {
        let all = model.capture_settings;
        return scroll()
            .flex_1()
            .bg(move || p.card())
            .child(
                view()
                    .p_6()
                    .gap_5()
                    .max_w(px(900.0))
                    .child(action("返回全部设置", p, move || all.set(false)))
                    .child(capture_settings(model, p)),
            )
            .into_element();
    }
    let export = model.clone();
    let choose = model.clone();
    let restore = model.clone();
    let state = model.clone();
    let source = model.backend.source();
    let mut content=view().p_6().gap_5().max_w(px(900.0))
        .child(caption("词库与数据",p))
        .child(text("把词语留在自己手中").text_size(px(29.0)))
        .child(text(format!("{} · {} 词",catalog_name(&model),model.backend.count())).text_size(px(20.0)))
        .child(caption(&format!("版本 {} · {}",source.version,source.license),p))
        .child(source_details(source.clone(), p, None))
        .child(text("备份包含收藏、语境、私人笔记、原词条快照、复习计划及评分日志。恢复会合并记录并保留较新的本机笔记。"))
        .child(action("导出完整备份",p,move ||export.export_backup()))
        .child(action("选择备份文件",p,move ||choose.choose_backup()))
        .child(dynamic(move || {
            let Some(backup)=state.pending_backup.get() else {return view().into_element();};
            let cancel=state.pending_backup;
            view().gap_3().p_5().bg(move ||p.sage())
                .child(text(format!("校验通过：{} 个收藏义项，{} 条复习日志。",backup.collection.words.len(),backup.collection.reviews.len())))
                .child(action("合并恢复备份",p,{let restore=restore.clone();move ||restore.restore_backup()}))
                .child(action("取消恢复",p,move ||cancel.set(None))).into_element()
        }))
        .child(caption("备份未加密，请保存到你信任的位置。清除浏览器站点数据或卸载应用可能删除本地记录。",p));
    for source in model.backend.additional_sources() {
        content = content
            .child(caption(
                &format!(
                    "补充来源：{} · {} · {}",
                    source_name(&source),
                    source.version,
                    source.license
                ),
                p,
            ))
            .child(source_details(source, p, None));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let choose = model.clone();
        content = content
            .child(action("安装离线词库", p, move || {
                choose.choose_dictionary()
            }))
            .child(caption(
                "选择 Lexora SQLite 词库，完整校验后复制到应用目录。重新打开应用后启用。",
                p,
            ));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let message = model.message;
        let install = model.clone();
        content = content.child(action("安装 JSON 离线词包", p, move || {
            let model = install.clone();
            spawn(async move {
                let result = async {
                    let Some(json) = crate::web_storage::pick_json(128 * 1024 * 1024).await? else {
                        return Ok(None);
                    };
                    model.backend.install_dictionary(&json).await.map(Some)
                }
                .await;
                model.message.set(match result {
                    Ok(Some(count)) => format!("已安装 {count} 词，刷新页面后启用。个人记录保留。"),
                    Ok(None) => "已取消安装。".into(),
                    Err(e) => format!("安装失败，原词库保留：{e}"),
                });
            });
        }));
        content = content.child(action("申请浏览器持久存储", p, move || {
            spawn(async move {
                message.set(match crate::web_storage::persist_storage().await {
                    Ok(true) => "浏览器已授予持久存储，仍建议定期导出备份。".into(),
                    Ok(false) => "浏览器未授予持久存储，请定期导出备份。".into(),
                    Err(e) => format!("存储申请失败：{e}"),
                });
            });
        }));
    }
    content = content.child(capture_settings(model.clone(), p));
    content = content
        .child(cloud_settings(model.clone(), p))
        .child(reader_settings(model.clone(), p))
        .child(text("Lexora · 词间 0.1.0").text_size(px(13.0)))
        .child(caption(
            "基础查词、收藏与复习无需账号。网络服务仅在你主动使用时连接。",
            p,
        ));
    scroll()
        .flex_1()
        .bg(move || p.card())
        .child(content)
        .into_element()
}

fn capture_settings(model: Model, p: Palette) -> AnyElement {
    let content = view().gap_3()
        .child(text("取词与划词翻译").text_size(px(23.0)))
        .child(caption("默认英汉互译。划选文字后显示工具条，悬停或点击搜索图标查看本地释义；点击大头针保留当前词，拖动浮窗标题可调整位置。联网翻译需主动点击。", p));
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    let content = {
        let mut content = content;
        let enable = model.clone();
        let disable = model.clone();
        let automatic = model.clone();
        let status = model.clone();
        content = content
            .child(caption("在其他应用中双击单词或拖动选中文字，松开鼠标后显示小工具条，悬停搜索图标展开释义。固定后保留当前词和窗口位置。普通单击不会建立选区。快捷键读取选区；macOS 和 Windows 无选区时尝试鼠标取词。系统划词每次启动需重新开启，不读取普通剪贴板、不自动联网。部分应用或受保护内容无法读取。", p))
            .child(text(move || format!("快捷键：{} · 系统划词：{}", if status.lookup.shortcut.get() { "已启用" } else { "已停用" }, if status.lookup.automatic.get() { "已开启" } else { "已关闭" })))
            .child(action("启用 Ctrl+Alt+D 取词快捷键", p, move || {
                enable.enable_shortcut()
            }))
            .child(action("停用取词快捷键", p, move || {
                disable.disable_shortcut()
            }))
            .child(action("开启／关闭系统划词", p, move || automatic.toggle_automatic_capture()));
        #[cfg(target_os = "macos")]
        {
            let message = model.message;
            content = content.child(caption("macOS：在系统设置 → 隐私与安全性中允许词间控制与读取其他应用。此项在当前系统显示为 Device Control and Data Access（设备控制和数据访问），其他版本可能位于辅助功能。授权后重新开启系统划词。更新应用后若仍提示缺少权限，请关闭再开启词间的授权开关，并重启应用。", p))
                .child(action("申请系统取词权限", p, move || {
                    let granted = crate::capture::request_permission();
                    message.set(if granted { "辅助功能权限已就绪。" } else { "请在系统设置中允许词间，然后重新启用取词。" }.into());
                }));
        }
        #[cfg(target_os = "linux")]
        {
            content = content.child(caption(
                "Linux 读取 X11 主选区；Wayland 请复制后使用剪贴板取词。",
                p,
            ));
        }
        content
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    let content = content.child(reader_settings(model, p));
    content.into_element()
}

fn cloud_settings(model: Model, p: Palette) -> AnyElement {
    let state = model.clone();
    view().pt_5().border_t_1().border_color(move ||p.line()).gap_3()
        .child(text("账号与同步").text_size(px(23.0)))
        .child(caption("仅主动同步时上传收藏、语境、笔记和复习日志。密码和令牌不写入本地设置；关闭应用后需重新登录。",p))
        .child(input().label("同步服务器").test_id("server").p_3().bg(move ||p.paper()).placeholder("https://你的服务器").value(move ||model.server.get()).on_change(move |v:&str|model.server.set(v.into())))
        .child(dynamic(move || {
            if let Some(session)=state.session.get() {
                let sync=state.clone();let logout=state.clone();let mut body=view().gap_3().child(text(format!("已登录：{}",session.account.username)))
                    .child(action("同步此设备",p,move ||sync.sync())).child(action("退出登录",p,move ||logout.logout()));
                let confirm=state.delete_confirmation;
                if confirm.get() {
                    let password=state.password;let delete=state.clone();
                    body=body.child(text("将永久删除云端账号与同步资料。本机资料保留；此设备仍绑定原账号，切换账号需独立资料目录。"))
                        .child(input().label("删除账号确认密码").masked(true).p_3().bg(move ||p.paper()).placeholder("重新输入密码").value(move ||password.get()).on_change(move |v:&str|password.set(v.into())))
                        .child(action("永久删除云端账号与资料",p,move ||delete.delete_account()))
                        .child(action("取消删除",p,move ||confirm.set(false)));
                } else {body=body.child(action("删除云端账号…",p,move ||confirm.set(true)));}
                if let Ok(collection)=state.backend.collection() {for word in collection.conflicts {body=body.child(view().p_3().bg(move ||p.paper()).child(caption("保留的冲突笔记（完整备份也包含它）",p)).child(text(word.note)).child(text(word.context.map(|c|c.sentence).unwrap_or_default())));}}
                return body.into_element();
            }
            let username=state.username;let password=state.password;let login=state.clone();let register=state.clone();
            view().gap_3()
                .child(input().label("账号").test_id("username").p_3().bg(move ||p.paper()).placeholder("账号：3–64 位英文、数字、-_.").value(move ||username.get()).on_change(move |v:&str|username.set(v.into())))
                .child(input().label("密码").test_id("password").masked(true).p_3().bg(move ||p.paper()).placeholder("密码：至少 12 字节").value(move ||password.get()).on_change(move |v:&str|password.set(v.into())))
                .child(action("登录",p,move ||login.login(false))).child(action("创建账号",p,move ||register.login(true))).into_element()
        })).into_element()
}
fn reader_settings(model: Model, p: Palette) -> AnyElement {
    let reading = model.reading;
    let word = model.reading_word;
    let lookup = model.clone();
    let clipboard = model.clone();
    let selection = model.clone();
    let selected = model.clone();
    view().pt_5().gap_3().border_t_1().border_color(move ||p.line())
        .child(text("阅读与语境摘录").text_size(px(23.0)))
        .child(caption("粘贴文本后划选单词或句子，即可显示划词工具条；也可手动输入单词摘录语境。原文仅保留在本次会话中。",p))
        .child(input().label("阅读文本").auto_correct(false).auto_capitalize(AutoCapitalize::None).test_id("reading").multiline(true).min_h(px(150.0)).p_3().bg(move ||p.paper()).value(move ||reading.get()).on_change(move |v:&str|reading.set(v.into())).on_selection_change(move |range: &nsh_core::element::Selection| selection.reading_selection(range.start, range.end)))
        .child(action("翻译阅读选区", p, move || selected.show_lookup(&selected.lookup.selected_reading.get(), crate::capture::Origin::Reading)))
        .child(input().label("阅读取词").placeholder("输入文本中的单词").p_3().bg(move ||p.paper()).value(move ||word.get()).on_change(move |v:&str|word.set(v.into())))
        .child(action("查词并摘录句子",p,move ||lookup.lookup_reading()))
        .child(action("读取剪贴板并查词",p,move ||clipboard.lookup_clipboard())).into_element()
}
