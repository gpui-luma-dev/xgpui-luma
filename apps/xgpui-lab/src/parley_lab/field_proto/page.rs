//! The Field prototype page: the six states of the design target, plus a required checkbox and a live
//! asynchronous check, once in each look from the same code.
use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use xgpui_luma_look_radix::Look;

use super::checkbox::StatusCheckbox;
use super::{Field, FieldLook, Validity};
use crate::parley_lab::text_field::page::font;
use crate::parley_lab::text_field::{ParleyTextField, ParleyTextFieldEvent};
use crate::screen::{Hero, LabScreen, TextRole, text};

struct Column {
    look: FieldLook,
    fields: Vec<Entity<Field>>,
    live: Option<Entity<Field>>,
}

pub struct FieldPage {
    look: Arc<Look>,
    columns: Vec<Column>,
    /// Which asynchronous check is current; an older one is ignored when it finishes.
    epoch: usize,
}

impl FieldPage {
    pub fn new(look: Arc<Look>, cx: &mut Context<Self>) -> Self {
        let mut page = Self { look, columns: Vec::new(), epoch: 0 };
        for (index, field_look) in [FieldLook::Ring, FieldLook::Glow].into_iter().enumerate() {
            let column = page.column(index, field_look, cx);
            page.columns.push(column);
        }
        page
    }

    fn input(
        &self,
        id: String,
        field_look: FieldLook,
        value: &str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Entity<ParleyTextField> {
        let input = ParleyTextField::new(id)
            .look(&self.look)
            .surface()
            .font(font())
            .value(value)
            .enabled(enabled)
            .spawn(cx);
        input.update(cx, |input, cx| input.set_field_look(Some(field_look), cx));
        input
    }

    fn column(&mut self, index: usize, look: FieldLook, cx: &mut Context<Self>) -> Column {
        let name = format!("field-{index}");
        let l = self.look.clone();
        let mut fields: Vec<Entity<Field>> = Vec::new();

        let input = self.input(format!("{name}-inactive"), look, "", true, cx);
        fields.push(cx.new(|cx| Field::new(l.clone(), "Account name", input, cx)));
        let input = self.input(format!("{name}-hover"), look, "", true, cx);
        fields.push(cx.new(|cx| Field::new(l.clone(), "Account name (hover it)", input, cx)));
        let input = self.input(format!("{name}-disabled"), look, "Albert Einstein", false, cx);
        fields.push(cx.new(|cx| Field::new(l.clone(), "Account name (disabled)", input, cx)));
        let input = self.input(format!("{name}-focus"), look, "Alb", true, cx);
        fields.push(cx.new(|cx| Field::new(l.clone(), "Account name (focus it)", input, cx)));
        let input = self.input(format!("{name}-pending"), look, "Albert Einstein", true, cx);
        fields.push(cx.new(|cx| {
            Field::new(l.clone(), "Account name", input, cx).validity(Validity::Pending, "Verification…", cx)
        }));
        let input = self.input(format!("{name}-error"), look, "Albert Einstein", true, cx);
        fields.push(
            cx.new(|cx| Field::new(l.clone(), "Account name", input, cx).validity(Validity::Invalid, "Name taken", cx)),
        );
        let input = self.input(format!("{name}-warning"), look, "albert", true, cx);
        fields.push(cx.new(|cx| {
            Field::new(l.clone(), "Account name", input, cx).validity(
                Validity::Warning,
                "Short names are easy to guess",
                cx,
            )
        }));
        let input = self.input(format!("{name}-required"), look, "", true, cx);
        fields.push(cx.new(|cx| {
            Field::new(l.clone(), "Account name", input, cx).required(cx).help("As it appears on your passport")
        }));
        let checkbox = cx.new(|cx| {
            StatusCheckbox::new(
                if index == 0 {
                    "field-checkbox-0"
                } else {
                    "field-checkbox-1"
                },
                "I accept the terms",
                cx,
            )
        });
        fields.push(cx.new(|cx| {
            Field::new(l.clone(), "Terms", checkbox, cx).required(cx).validity(
                Validity::Invalid,
                "Accept to continue",
                cx,
            )
        }));

        // Live: type to run an asynchronous check; "Albert Einstein" is taken.
        let live = ParleyTextField::new(format!("{name}-live"))
            .look(&self.look)
            .surface()
            .font(font())
            .placeholder("Type a name; Albert Einstein is taken")
            .on_event(cx, move |this: &mut Self, event, cx| {
                if let ParleyTextFieldEvent::Change { value } = event {
                    this.check(index, value.clone(), cx);
                }
            })
            .spawn(cx);
        live.update(cx, |input, cx| input.set_field_look(Some(look), cx));
        let live = cx.new(|cx| {
            Field::new(l.clone(), "Account name (live check)", live, cx).required(cx).validity(
                Validity::Invalid,
                "Account name is required",
                cx,
            )
        });
        Column { look, fields, live: Some(live) }
    }

    pub(super) fn check(&mut self, column: usize, value: String, cx: &mut Context<Self>) {
        let Some(field) = self.columns.get(column).and_then(|column| column.live.clone()) else {
            return;
        };
        self.epoch += 1;
        let epoch = self.epoch;
        if value.is_empty() {
            field.update(cx, |field, cx| {
                field.set_validity(Validity::Invalid, Some("Account name is required".into()), cx)
            });
            return;
        }
        field.update(cx, |field, cx| field.set_validity(Validity::Pending, Some("Verification…".into()), cx));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(700)).await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| {
                    if this.epoch != epoch {
                        return;
                    }
                    let (validity, message): (_, Option<SharedString>) =
                        if value.eq_ignore_ascii_case("Albert Einstein") {
                            (Validity::Invalid, Some("Name taken".into()))
                        } else {
                            (Validity::Valid, None)
                        };
                    if let Some(live) = this.columns.get(column).and_then(|column| column.live.clone()) {
                        live.update(cx, |field, cx| field.set_validity(validity, message, cx));
                    }
                });
            }
        })
        .detach();
    }
}

#[cfg(all(test, feature = "test-support"))]
impl FieldPage {
    pub(super) fn live_validity(&self, column: usize, cx: &gpui::App) -> Validity {
        self.columns[column].live.as_ref().expect("a live field").read(cx).current_validity()
    }
}

impl Render for FieldPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let columns = self.columns.iter().map(|column| {
            let title = match column.look {
                FieldLook::Ring => "Ring look: offset focus ring, tinted by validity",
                FieldLook::Glow => "Glow look: focus recolors the border and glows",
            };
            div()
                .flex()
                .flex_col()
                .gap_3()
                .w(px(340.))
                .child(text(&self.look, TextRole::Name, title))
                .children(column.fields.iter().cloned())
                .children(column.live.iter().cloned())
        });
        LabScreen::new("field-proto", self.look.clone())
            .crumb("xgpui-parley", "Field")
            .title("Field")
            .lede("A label, a control and a message line, with validity and required, around any control (#482).")
            .hero(Hero::full(div().id("field-proto-page").flex().flex_row().flex_wrap().gap_8().children(columns)))
            .note(
                "Both columns come from the same code; only the look differs. The checkbox is SDK-owned, so it \
                 takes the ring look in both columns.",
            )
            .into_any_element()
    }
}
