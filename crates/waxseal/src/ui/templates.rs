//! Note templates: the built-in professional formats and your own, with an editor.

use rune::{Cx, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::shell::Page;
use rune_kit::{Kit, ScrollBar, Switch, TextArea, TextInput};
use waxseal_core::model::{Template, TemplateSection, new_id};
use waxseal_core::templates;

use super::widgets::*;
use crate::state::*;
use crate::theme::{self, Ink};

fn list(s: &App, k: &Kit, ink: &Ink) -> El {
    let editing = s.template_edit.as_ref().map(|e| e.template.id.clone());
    let mut c = col()
        .key("template-list")
        .role("listbox")
        .label("Templates")
        .w(260.0)
        .h_full()
        .gap(4.0)
        .padding(12.0)
        .fill(ink.paper2)
        .border_sides([0.0, 1.0, 0.0, 0.0], ink.rule)
        .focus_group();
    c = c.child(section_label("Templates", ink).px(8.0).py(6.0));
    for t in s.template_refs() {
        let selected = editing.as_deref() == Some(t.id.as_str());
        let id = t.id.clone();
        let modified = t.builtin && s.library.templates.iter().any(|u| u.id == t.id);
        c = c.child(
            row()
                .key(format!("tl-{}", t.id))
                .role("option")
                .label(t.name.clone())
                .checked(selected)
                .focusable(true)
                .focus_selected(selected)
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(8.0)
                .center_y()
                .radius(6.0)
                .border(1.0, if selected { ink.wax_ink.alpha(0.45) } else { rune::Color::TRANSPARENT })
                .fill(if selected { ink.wax_tint } else { rune::Color::TRANSPARENT })
                .hover_fill(if selected { ink.wax_tint } else { ink.paper3 })
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut App| {
                    let chosen = s.template(&id);
                    s.template_edit = Some(TemplateEditor::new(&chosen));
                })
                .child(
                    col().grow(1.0).min_w(0.0).gap(1.0).child(text(t.name.clone()).font(theme::UI_MEDIUM).color(ink.ink).truncate()).child(
                        text(if modified {
                            format!("{} · edited", t.audience)
                        } else if t.builtin {
                            t.audience.clone()
                        } else {
                            "Your template".into()
                        })
                        .font(theme::SMALL)
                        .color(ink.ink3)
                        .truncate(),
                    ),
                ),
        );
    }
    c.child(row().mt(8.0).child(quiet_button("template-new", "New template", Some(&PLUS), ink, |s, _| {
        let t = Template {
            id: new_id("t"),
            name: "New template".into(),
            audience: "Your own".into(),
            description: String::new(),
            builtin: false,
            style: "Clear, factual notes.".into(),
            header_note: String::new(),
            sections: vec![TemplateSection { id: "summary_points".into(), title: "Key points".into(), instruction: "The main points discussed.".into() }],
            action_items: true,
            decisions: true,
            follow_ups: true,
        };
        s.template_edit = Some(TemplateEditor::new(&t));
    })))
    // The list scrolls once it's taller than the window: the built-ins, then your own.
    .min_h(0.0)
    .scroll(ScrollSpec::default())
    .scroll_bar(k)
}

fn field(label: &str, input: El, ink: &Ink) -> El {
    col().w_full().gap(5.0).child(text(label.to_owned()).font(theme::SMALL_MEDIUM).color(ink.ink2)).child(input)
}

fn editor(s: &App, k: &Kit, ink: &Ink) -> El {
    let Some(e) = &s.template_edit else {
        return col()
            .key("template-empty")
            .grow(1.0)
            .h_full()
            .center()
            .gap(8.0)
            .child(seal(40.0, ink))
            .child(text("Notes in the shape your work needs").font(theme::HEADING).color(ink.ink))
            .child(
                text("Pick a template to see or edit it. Each section tells the local model what to write under that heading.")
                    .font(theme::UI)
                    .color(ink.ink2)
                    .wrap()
                    .max_w(420.0),
            );
    };
    let builtin = e.template.builtin;
    let mut sections = col().w_full().gap(10.0);
    for i in 0..e.sections.len() {
        sections = sections.child(
            card(ink)
                .key(format!("sec-{i}"))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&e.sections[i].1)
                                .label(format!("Section {} title", i + 1))
                                .placeholder("Heading")
                                .width(None)
                                .on_edit(move |s: &mut App| &mut s.template_edit.as_mut().expect("editor").sections[i].1)
                                .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                                .build(k)
                                .grow(1.0),
                        )
                        .child(
                            quiet_button(&format!("sec-up-{i}"), "↑", None, ink, move |s, _| {
                                if let Some(e) = s.template_edit.as_mut().filter(|_| i > 0) {
                                    e.sections.swap(i, i - 1);
                                    e.dirty = true;
                                }
                            })
                            .label("Move section up"),
                        )
                        .child(quiet_button(&format!("sec-del-{i}"), "Remove", None, ink, move |s, _| {
                            if let Some(e) = s.template_edit.as_mut()
                                && e.sections.len() > 1
                            {
                                e.sections.remove(i);
                                e.dirty = true;
                            }
                        })),
                )
                .child(
                    TextArea::new(&e.sections[i].2)
                        .label(format!("Section {} instructions", i + 1))
                        .width(None)
                        .on_edit(move |s: &mut App| &mut s.template_edit.as_mut().expect("editor").sections[i].2)
                        .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                        .build(k)
                        .min_h(54.0),
                ),
        );
    }
    let t = &e.template;
    let content = col()
        .key("template-editor")
        .w_full()
        .max_w(680.0)
        .px(28.0)
        .py(22.0)
        .gap(14.0)
        .child(text(if builtin { "Built-in template" } else { "Your template" }).font(theme::LABEL).color(ink.ink3))
        .child(field(
            "Name",
            TextInput::new(&e.name)
                .label("Name")
                .width(None)
                .on_edit(|s: &mut App| &mut s.template_edit.as_mut().expect("editor").name)
                .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                .build(k),
            ink,
        ))
        .child(field(
            "For",
            TextInput::new(&e.audience)
                .label("For")
                .placeholder("e.g. Attorneys")
                .width(None)
                .on_edit(|s: &mut App| &mut s.template_edit.as_mut().expect("editor").audience)
                .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                .build(k),
            ink,
        ))
        .child(field(
            "Description",
            TextInput::new(&e.description)
                .label("Description")
                .width(None)
                .on_edit(|s: &mut App| &mut s.template_edit.as_mut().expect("editor").description)
                .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                .build(k),
            ink,
        ))
        .child(field(
            "Style and rules for the whole note",
            TextArea::new(&e.style)
                .label("Style")
                .width(None)
                .on_edit(|s: &mut App| &mut s.template_edit.as_mut().expect("editor").style)
                .on_change(|s: &mut App, _tx: &mut Tx| mark(s))
                .build(k)
                .min_h(70.0),
            ink,
        ))
        .child(section_label("Sections", ink).mt(6.0))
        .child(sections)
        .child(row().child(quiet_button("section-add", "Add section", Some(&PLUS), ink, |s, _| {
            if let Some(e) = s.template_edit.as_mut() {
                e.sections.push((String::new(), rune::TextEdit::new(""), rune::TextEdit::new("")));
                e.dirty = true;
            }
        })))
        .child(section_label("Also include", ink).mt(6.0))
        .child(
            Switch::new(t.action_items)
                .label("Action items")
                .on_toggle(|s: &mut App| toggle(s, |t| t.action_items = !t.action_items))
                .build(k)
                .key("inc-actions"),
        )
        .child(Switch::new(t.decisions).label("Decisions").on_toggle(|s: &mut App| toggle(s, |t| t.decisions = !t.decisions)).build(k).key("inc-decisions"))
        .child(Switch::new(t.follow_ups).label("Follow-ups").on_toggle(|s: &mut App| toggle(s, |t| t.follow_ups = !t.follow_ups)).build(k).key("inc-followups"))
        .child(row().w_full().gap(8.0).mt(10.0).child(wax_button("template-save", "Save template", None, ink, e.dirty, |s, _| save(s))).child(
            if builtin && s.library.templates.iter().any(|u| u.id == t.id) {
                quiet_button("template-reset", "Restore default", None, ink, |s, _| {
                    let Some(e) = s.template_edit.take() else {
                        return;
                    };
                    s.library.templates.retain(|u| u.id != e.template.id);
                    s.save_library();
                    if let Some(b) = templates::builtins().iter().find(|b| b.id == e.template.id) {
                        s.template_edit = Some(TemplateEditor::new(b));
                    }
                    s.toast("Template restored.", false);
                })
            } else if !builtin {
                quiet_button("template-delete", "Delete", None, ink, |s, _| {
                    let Some(e) = s.template_edit.take() else {
                        return;
                    };
                    s.library.templates.retain(|u| u.id != e.template.id);
                    if s.library.default_template == e.template.id {
                        s.library.default_template = "general".into();
                    }
                    s.save_library();
                    s.toast("Template deleted.", false);
                })
            } else {
                el()
            },
        ));
    col().key("template-scroll").grow(1.0).h_full().min_h(0.0).scroll(ScrollSpec::default()).child(content).scroll_bar(k)
}

fn mark(s: &mut App) {
    if let Some(e) = s.template_edit.as_mut() {
        e.dirty = true;
    }
}

fn toggle(s: &mut App, f: fn(&mut Template)) {
    if let Some(e) = s.template_edit.as_mut() {
        f(&mut e.template);
        e.dirty = true;
    }
}

fn save(s: &mut App) {
    let Some(e) = s.template_edit.as_mut() else {
        return;
    };
    let t = e.build();
    if t.name.is_empty() || t.sections.is_empty() {
        s.toast("A template needs a name and at least one section.", true);
        return;
    }
    s.library.templates.retain(|u| u.id != t.id);
    s.library.templates.push(t.clone());
    s.save_library();
    s.template_edit = Some(TemplateEditor::new(&t));
    s.toast(format!("Saved “{}”.", t.name), false);
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, ink: &Ink) -> El {
    let content = row().key("templates").w_full().h_full().min_h(0.0).fill(ink.paper).child(list(s, k, ink)).child(editor(s, k, ink));
    let back = quiet_button("templates-back", "Library", Some(&BACK), ink, |s, _| s.screen = Screen::Library);
    Page::new(content).title("Templates").leading(back).titlebar_inset(cx.titlebar_inset()).flat_main(true).build(k)
}
