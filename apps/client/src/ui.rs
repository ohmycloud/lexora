//! Paper, ink and forest: an adaptive reading interface built from NSH primitives.

use crate::model::{Model, Page};
use lexora_domain::{Lexeme, MatchKind, Sense};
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

fn primary_definition(sense: &Sense) -> &str {
    if sense.definition_zh.is_empty() {
        &sense.definition_en
    } else {
        &sense.definition_zh
    }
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
    let p = Palette(model.night);
    let layout = model.clone();
    let message = model.message;
    let page = model.page;
    let mobile_detail = model.mobile_detail;
    let review_nav = model.clone();
    let settings_nav = model.clone();
    view()
        .flex_1()
        .p_safe_area()
        .bg(move || p.paper())
        .text_color(move || p.ink())
        .child(header(model.clone()))
        .child(search_bar(model.clone()))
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
                let review_nav = review_nav.clone();
                view()
                    .flex_row()
                    .gap_1()
                    .px_3()
                    .py_3()
                    .border_t_1()
                    .border_color(move || p.line())
                    .child(view().flex_1().child(action("词典", p, move || {
                        page.set(Page::Dictionary);
                        mobile_detail.set(false);
                    })))
                    .child(view().flex_1().child(action("生词本", p, move || {
                        page.set(Page::Wordbook);
                        mobile_detail.set(false);
                    })))
                    .child(view().flex_1().child(action("复习", p, move || {
                        review_nav.refresh_learning();
                        page.set(Page::Review);
                        mobile_detail.set(false);
                    })))
                    .child(view().flex_1().child(action("设置", p, move || {
                        settings_nav.page.set(Page::Settings);
                        mobile_detail.set(false);
                    })))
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
}

fn header(model: Model) -> impl IntoElement {
    let p = Palette(model.night);
    let page = model.page;
    let saved = model.saved;
    let mobile = model.mobile_detail;
    let toggle = model.clone();
    let review_nav = model.clone();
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
                view()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(action("词典", p, move || {
                        page.set(Page::Dictionary);
                        mobile.set(false);
                    }))
                    .child(
                        view()
                            .role(AccessibilityRole::Button)
                            .label("生词本")
                            .cursor_pointer()
                            .px_3()
                            .py_3()
                            .on_press(move || {
                                page.set(Page::Wordbook);
                                mobile.set(false);
                            })
                            .child(
                                text(move || format!("生词本 {}", saved.get().len()))
                                    .text_size(px(13.0)),
                            ),
                    )
            },
        ))
        .child(when(
            move || window().width >= px(720.0),
            move || {
                let review_nav = review_nav.clone();
                view()
                    .flex_row()
                    .gap_2()
                    .child(action("复习", p, move || {
                        review_nav.refresh_learning();
                        page.set(Page::Review);
                        mobile.set(false);
                    }))
                    .child(action("设置", p, move || {
                        page.set(Page::Settings);
                        mobile.set(false);
                    }))
            },
        ))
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
                                && !lexora_dictionary::normalize_translation(primary_definition(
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
                                primary_definition(sense),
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
            text(meaning.to_owned())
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
                .child(caption("THE DICTIONARY / 词与世界", p))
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
                        .child(caption("ETYMOLOGY / 词源", p))
                        .child(
                            text(origin.clone())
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
                                model.backend.entry_source(&entry).name,
                                model.backend.entry_source(&entry).license
                            ),
                            p,
                        ))
                        .child(caption(&model.backend.entry_source(&entry).attribution, p))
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
                    text(sense.part_of_speech.clone())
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
            text(sense.definition_zh.clone())
                .text_size(px(19.0))
                .text_color(move || p.ink()),
        )
        .child(
            text(sense.definition_en.clone())
                .text_size(px(15.0))
                .text_color(move || p.muted()),
        )
        .children(sense.examples.iter().map(|example| {
            view()
                .p_5()
                .gap_3()
                .rounded_lg()
                .bg(move || p.paper())
                .child(caption("IN CONTEXT / 在语境中", p))
                .child(
                    text(example.en.clone())
                        .font_family("Georgia")
                        .text_size(px(19.0)),
                )
                .child(
                    text(example.zh.clone())
                        .text_size(px(13.0))
                        .text_color(move || p.muted()),
                )
        }))
        .child(sense.usage.as_ref().map(|usage| {
            text(usage.clone())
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
        .child(caption("KEEP EXPLORING / 词语之间", p))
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
        .child(caption("YOUR WORDS / 我的语境", p))
        .child(
            text(move || {
                title_model
                    .selected
                    .get()
                    .and_then(|e| e.senses.into_iter().find(|s| s.id == sense.get()))
                    .map(|s| format!("{} · {}", s.part_of_speech, primary_definition(&s)))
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
                .child(caption("WORDS TO KEEP / 语境复习", p))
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
                    .child(caption(&sense.part_of_speech, p))
                    .child(text(sense.definition_zh).text_size(px(22.0)))
                    .child(text(sense.definition_en).text_size(px(16.0)));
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
    let export = model.clone();
    let choose = model.clone();
    let restore = model.clone();
    let state = model.clone();
    let source = model.backend.source();
    let mut content=view().p_6().gap_5().max_w(px(900.0))
        .child(caption("YOUR LIBRARY / 词库与数据",p))
        .child(text("把词语留在自己手中").text_size(px(29.0)))
        .child(text(format!("{} · {} 词",catalog_name(&model),model.backend.count())).text_size(px(20.0)))
        .child(caption(&format!("版本 {} · {}",source.version,source.license),p))
        .child(text(source.attribution).text_size(px(13.0)).text_color(move ||p.muted()))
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
                    source.name, source.version, source.license
                ),
                p,
            ))
            .child(caption(&source.attribution, p));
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
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let enable = model.clone();
        content = content
            .child(action("启用 Ctrl+Alt+D 取词快捷键", p, move || {
                enable.enable_shortcut()
            }))
            .child(action("停用取词快捷键", p, move || {
                nsh_core::element::desktop::unregister_global_shortcut("ctrl+alt+d")
            }));
    }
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
    view().pt_5().gap_3().border_t_1().border_color(move ||p.line())
        .child(text("阅读与语境摘录").text_size(px(23.0)))
        .child(caption("粘贴自己的文本，输入要查的词；对应句子会进入笔记草稿，点击保存后收藏。文本留在本机会话中。",p))
        .child(input().label("阅读文本").multiline(true).min_h(px(150.0)).p_3().bg(move ||p.paper()).value(move ||reading.get()).on_change(move |v:&str|reading.set(v.into())))
        .child(input().label("阅读取词").placeholder("输入文本中的单词").p_3().bg(move ||p.paper()).value(move ||word.get()).on_change(move |v:&str|word.set(v.into())))
        .child(action("查词并摘录句子",p,move ||lookup.lookup_reading()))
        .child(action("读取剪贴板并查词",p,move ||clipboard.lookup_clipboard())).into_element()
}
