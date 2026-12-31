use std::sync::Arc;

use gpui::{AnyElement, App, AppContext, SharedString, Window};

use super::control::PagerControl;
use super::template::{PagerTemplate, ThemedPagerTemplate, default_pager_template, template_with_modifier};
use super::theme::PagerTheme;
use crate::infra::icon::IconSource;
use crate::infra::label::{IntegerFormatter, UiText};

pub type PagerInfoSlot =
    Arc<dyn for<'a> Fn(&PagerRenderModel<'a>, &mut Window, &mut App) -> AnyElement + Send + Sync + 'static>;
pub type PagerPageIndicatorFormatter = Arc<dyn Fn(usize, usize) -> UiText + Send + Sync + 'static>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PagerStyle {
    Minimal,
    #[default]
    MinimalEdge,
    Numeric,
}

impl PagerStyle {
    /// Stylesheet key for per-presentation geometry overrides.
    pub fn stylesheet_key(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::MinimalEdge => "minimal-edge",
            Self::Numeric => "numeric",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PagerPageItem {
    Page(usize),
    Gap { target: usize },
}

#[derive(Clone)]
pub struct PagerTemplateParameters {
    /// One-based current page and display page count.
    pub page_indicator_formatter: Option<PagerPageIndicatorFormatter>,
    /// Accessible name for the navigation group.
    pub aria_label: Option<UiText>,
    /// Keep accessible navigation names when showing only icons.
    pub show_navigation_labels: bool,
    pub page_size_label: Option<UiText>,
    pub page_size_trigger_width: f32,
    pub first_label: Option<UiText>,
    pub previous_label: Option<UiText>,
    pub next_label: Option<UiText>,
    pub last_label: Option<UiText>,
    pub show_first_last: bool,
    pub numeric_slot_count: usize,
}

impl Default for PagerTemplateParameters {
    fn default() -> Self {
        Self {
            page_indicator_formatter: None,
            aria_label: None,
            show_navigation_labels: true,
            page_size_label: None,
            page_size_trigger_width: crate::theme::stylesheet::SharedGeometry::sdk().page_size_trigger_width,
            first_label: None,
            previous_label: None,
            next_label: None,
            last_label: None,
            show_first_last: true,
            numeric_slot_count: crate::theme::stylesheet::CommonStylesheet::sdk_default().row_limits.resolve("pager").1,
        }
    }
}

impl PagerTemplateParameters {
    /// Format the one-based page and total in the active locale. Omit to hide the indicator.
    pub fn page_indicator<U: Into<UiText>>(
        mut self,
        formatter: impl Fn(usize, usize) -> U + Send + Sync + 'static,
    ) -> Self {
        self.page_indicator_formatter = Some(Arc::new(move |page, total| formatter(page, total).into()));
        self
    }

    /// A literal formatter retained for existing callers.
    pub fn page_indicator_formatter<F>(self, formatter: F) -> Self
    where
        F: Fn(usize, usize) -> SharedString + Send + Sync + 'static,
    {
        self.page_indicator(formatter)
    }

    /// Name the navigation group for assistive technology.
    pub fn aria_label(mut self, label: impl Into<UiText>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Hide visible navigation text while retaining the names on icon buttons.
    pub fn show_navigation_labels(mut self, show: bool) -> Self {
        self.show_navigation_labels = show;
        self
    }

    pub fn page_size_label(mut self, label: impl Into<UiText>) -> Self {
        self.page_size_label = Some(label.into());
        self
    }

    pub fn page_size_label_opt(mut self, label: Option<impl Into<UiText>>) -> Self {
        self.page_size_label = label.map(Into::into);
        self
    }

    pub fn page_size_trigger_width(mut self, width: f32) -> Self {
        self.page_size_trigger_width = width;
        self
    }

    pub fn first_label(mut self, label: impl Into<UiText>) -> Self {
        self.first_label = Some(label.into());
        self
    }

    pub fn previous_label(mut self, label: impl Into<UiText>) -> Self {
        self.previous_label = Some(label.into());
        self
    }

    pub fn next_label(mut self, label: impl Into<UiText>) -> Self {
        self.next_label = Some(label.into());
        self
    }

    pub fn last_label(mut self, label: impl Into<UiText>) -> Self {
        self.last_label = Some(label.into());
        self
    }

    pub fn show_first_last(mut self, show_first_last: bool) -> Self {
        self.show_first_last = show_first_last;
        self
    }

    pub fn numeric_slot_count(mut self, numeric_slot_count: usize) -> Self {
        self.numeric_slot_count = numeric_slot_count;
        self
    }
}

#[derive(Clone)]
pub struct PagerModel {
    pub(crate) id: SharedString,
    pub(crate) current_page: usize,
    pub(crate) page_count: usize,
    pub(crate) page_size: usize,
    pub(crate) page_size_options: Vec<usize>,
    pub(crate) dismiss: crate::infra::popup_dismiss::PopupDismiss,
    pub(crate) enabled: bool,
    pub(crate) style: PagerStyle,
    pub(crate) info_text: Option<UiText>,
    pub(crate) info_slot: Option<PagerInfoSlot>,
    pub(crate) template_parameters: PagerTemplateParameters,
    pub(crate) numeric_slot_count_explicit: bool,
    pub(crate) page_size_trigger_width_explicit: bool,
    pub(crate) icons_explicit: bool,
    pub(crate) icons: PagerIcons,
    pub(crate) theme: Option<Arc<dyn PagerTheme>>,
    pub(crate) template: Arc<dyn PagerTemplate>,
}

#[derive(Clone, Debug)]
pub struct PagerIcons {
    /// Ellipsis or other gap-jump glyph.
    pub gap: IconSource,
    pub page_size_open: IconSource,
    pub page_size_closed: IconSource,
    pub first: IconSource,
    pub previous: IconSource,
    pub next: IconSource,
    pub last: IconSource,
}

impl Default for PagerIcons {
    fn default() -> Self {
        Self::from_stylesheet(crate::theme::stylesheet::CommonStylesheet::sdk_default())
    }
}
impl PagerIcons {
    /// Mirror horizontal icon pairs. Page-size indicators remain vertical.
    pub fn mirror(&mut self) {
        std::mem::swap(&mut self.first, &mut self.last);
        std::mem::swap(&mut self.previous, &mut self.next);
    }

    /// Resolve default icon roles before applying explicit consumer icon overrides.
    pub fn from_stylesheet(sheet: &crate::theme::stylesheet::CommonStylesheet) -> Self {
        use crate::theme::stylesheet::IconRole;
        Self {
            gap: sheet.icons.resolve(IconRole::PagerGap),
            page_size_open: sheet.icons.resolve(IconRole::MenuExpanded),
            page_size_closed: sheet.icons.resolve(IconRole::MenuCollapsed),
            first: sheet.icons.resolve(IconRole::PagerFirst),
            previous: sheet.icons.resolve(IconRole::PagerPrevious),
            next: sheet.icons.resolve(IconRole::PagerNext),
            last: sheet.icons.resolve(IconRole::PagerLast),
        }
    }
}

pub struct PagerRenderModel<'a> {
    pub id: &'a SharedString,
    pub current_page: usize,
    pub page_count: usize,
    pub page_size: usize,
    pub page_size_options: &'a [usize],
    pub page_size_open: bool,
    /// Highlighted option index while browsing sizes, independent of the committed size.
    pub page_size_active: Option<usize>,
    /// The navigation group has keyboard-visible focus.
    pub focus_visible: bool,
    pub enabled: bool,
    pub style: PagerStyle,
    pub info_text: Option<&'a SharedString>,
    pub info_slot: Option<&'a PagerInfoSlot>,
    pub template_parameters: &'a PagerTemplateParameters,
    pub icons: &'a PagerIcons,
}

impl PagerRenderModel<'_> {
    pub fn display_current_page(&self) -> usize {
        if self.page_count == 0 {
            1
        } else {
            self.current_page.min(self.page_count.saturating_sub(1)) + 1
        }
    }

    pub fn display_page_count(&self) -> usize {
        self.page_count.max(1)
    }

    /// Resolve the optional page message in the current locale.
    pub fn page_indicator(&self, cx: &App) -> Option<SharedString> {
        self.page_message(self.display_current_page(), cx)
    }

    /// Name a zero-based page target, including a numeric gap jump.
    pub fn target_name(&self, page: usize, cx: &App) -> SharedString {
        let number = page.saturating_add(1).min(self.display_page_count());
        self.page_message(number, cx).unwrap_or_else(|| IntegerFormatter::format(number, cx))
    }

    fn page_message(&self, number: usize, cx: &App) -> Option<SharedString> {
        self.template_parameters
            .page_indicator_formatter
            .as_ref()
            .map(|format| format(number, self.display_page_count()).resolve(cx))
    }

    pub fn page_size_label(&self, cx: &App) -> Option<SharedString> {
        self.template_parameters.page_size_label.as_ref().map(|label| label.resolve(cx))
    }

    pub fn page_size_trigger_width(&self) -> f32 {
        let width = self.template_parameters.page_size_trigger_width;
        if width.is_finite() && width > 0.0 {
            width
        } else {
            crate::theme::stylesheet::SharedGeometry::sdk().page_size_trigger_width
        }
    }

    pub fn first_label(&self, cx: &App) -> Option<SharedString> {
        self.template_parameters.first_label.as_ref().map(|label| label.resolve(cx))
    }

    pub fn previous_label(&self, cx: &App) -> Option<SharedString> {
        self.template_parameters.previous_label.as_ref().map(|label| label.resolve(cx))
    }

    pub fn next_label(&self, cx: &App) -> Option<SharedString> {
        self.template_parameters.next_label.as_ref().map(|label| label.resolve(cx))
    }

    pub fn last_label(&self, cx: &App) -> Option<SharedString> {
        self.template_parameters.last_label.as_ref().map(|label| label.resolve(cx))
    }

    pub fn show_first_last(&self) -> bool {
        self.template_parameters.show_first_last
    }

    pub fn numeric_slot_count(&self) -> usize {
        self.template_parameters.numeric_slot_count.max(5)
    }

    pub fn at_first(&self) -> bool {
        self.current_page == 0
    }

    pub fn at_last(&self) -> bool {
        self.current_page + 1 >= self.page_count.max(1)
    }
}

pub struct PagerBuilder {
    callbacks: crate::infra::callbacks::EventCallbacks<crate::controls::pager::PagerEvent>,

    pub(crate) model: PagerModel,
}

/// Configure navigation button names and layout.
pub struct PagerNavigationBuilder<'a> {
    model: &'a mut PagerModel,
}

impl PagerNavigationBuilder<'_> {
    pub fn first(self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.first_label = Some(label.into());
        self
    }

    pub fn previous(self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.previous_label = Some(label.into());
        self
    }

    pub fn next(self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.next_label = Some(label.into());
        self
    }

    pub fn last(self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.last_label = Some(label.into());
        self
    }

    /// Hide visible navigation text while retaining the names on icon buttons.
    pub fn show_labels(self, show: bool) -> Self {
        self.model.template_parameters.show_navigation_labels = show;
        self
    }

    pub fn show_first_last(self, show_first_last: bool) -> Self {
        self.model.template_parameters.show_first_last = show_first_last;
        self
    }

    pub fn numeric_slot_count(self, numeric_slot_count: usize) -> Self {
        self.model.numeric_slot_count_explicit = true;
        self.model.template_parameters.numeric_slot_count = numeric_slot_count;
        self
    }
}

/// Configure the page size. Supply both a label and options to show the picker.
pub struct PagerPageSizeBuilder<'a> {
    model: &'a mut PagerModel,
}

impl PagerPageSizeBuilder<'_> {
    pub fn value(self, page_size: usize) -> Self {
        self.model.page_size = page_size.max(1);
        self
    }

    pub fn options(self, page_size_options: impl IntoIterator<Item = usize>) -> Self {
        self.model.page_size_options = page_size_options.into_iter().map(|size| size.max(1)).collect();
        self
    }

    pub fn label(self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.page_size_label = Some(label.into());
        self
    }

    pub fn label_opt(self, label: Option<impl Into<UiText>>) -> Self {
        self.model.template_parameters.page_size_label = label.map(Into::into);
        self
    }

    pub fn trigger_width(self, width: f32) -> Self {
        self.model.page_size_trigger_width_explicit = true;
        self.model.template_parameters.page_size_trigger_width = width;
        self
    }

    /// The size picker dismisses on outside click, Escape or focus loss by default.
    pub fn dismiss(self, dismiss: crate::infra::popup_dismiss::PopupDismiss) -> Self {
        self.model.dismiss = dismiss;
        self
    }
}

impl PagerBuilder {
    /// Append an owner-bound handler for every semantic event.
    /// Registrations append in order; released owners are skipped.
    pub fn on_event<M: 'static>(
        mut self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, &crate::controls::pager::PagerEvent, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.callbacks = self.callbacks.on_event(cx, callback);
        self
    }

    /// Handle `PagerEvent::PageChanged` through the existing event stream.
    pub fn on_page_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, usize, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::pager::PagerEvent::PageChanged { page } = event {
                callback(owner, *page, cx);
            }
        })
    }

    /// Handle `PagerEvent::PageSizeChanged` through the existing event stream.
    pub fn on_page_size_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, usize, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::pager::PagerEvent::PageSizeChanged { page_size } = event {
                callback(owner, *page_size, cx);
            }
        })
    }

    /// Handle `PagerEvent::PageSizeOpenChanged` through the existing event stream.
    pub fn on_page_size_open_changed<M: 'static>(
        self,
        cx: &gpui::Context<M>,
        callback: impl Fn(&mut M, bool, &mut gpui::Context<M>) + 'static,
    ) -> Self {
        self.on_event(cx, move |owner, event, cx| {
            if let crate::controls::pager::PagerEvent::PageSizeOpenChanged { open } = event {
                callback(owner, *open, cx);
            }
        })
    }

    pub fn new(id: impl Into<SharedString>) -> Self {
        Self {
            callbacks: Default::default(),

            model: PagerModel {
                id: id.into(),
                current_page: 0,
                page_count: 0,
                page_size: 10,
                page_size_options: vec![10, 25],
                dismiss: crate::infra::popup_dismiss::PopupDismiss::LIGHT,
                enabled: true,
                style: PagerStyle::MinimalEdge,
                info_text: None,
                info_slot: None,
                template_parameters: PagerTemplateParameters::default(),
                numeric_slot_count_explicit: false,
                page_size_trigger_width_explicit: false,
                icons_explicit: false,
                icons: PagerIcons::default(),
                theme: None,
                template: default_pager_template(),
            },
        }
    }

    pub fn current_page(mut self, current_page: usize) -> Self {
        self.model.current_page = current_page;
        self
    }

    pub fn page_count(mut self, page_count: usize) -> Self {
        self.model.page_count = page_count;
        self
    }

    /// Configure navigation button names and layout.
    pub fn navigation(
        mut self,
        configure: impl FnOnce(PagerNavigationBuilder<'_>) -> PagerNavigationBuilder<'_>,
    ) -> Self {
        configure(PagerNavigationBuilder { model: &mut self.model });
        self
    }

    /// Configure the page size. Supply both a label and options to show the picker.
    pub fn page_size(mut self, configure: impl FnOnce(PagerPageSizeBuilder<'_>) -> PagerPageSizeBuilder<'_>) -> Self {
        configure(PagerPageSizeBuilder { model: &mut self.model });
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.model.enabled = enabled;
        self
    }

    /// Capture default glyphs; explicit `.icons(...)` wins in either method order.
    pub fn stylesheet(mut self, stylesheet: &crate::theme::stylesheet::CommonStylesheet) -> Self {
        if !self.model.numeric_slot_count_explicit {
            self.model.template_parameters.numeric_slot_count = stylesheet.row_limits.resolve("pager").1;
        }
        if !self.model.page_size_trigger_width_explicit {
            self.model.template_parameters.page_size_trigger_width =
                crate::theme::stylesheet::SharedGeometry::sdk().page_size_trigger_width;
        }
        if !self.model.icons_explicit {
            self.model.icons = PagerIcons::from_stylesheet(stylesheet);
        }
        self
    }

    pub fn icons(mut self, icons: PagerIcons) -> Self {
        self.model.icons_explicit = true;
        self.model.icons = icons;
        self
    }

    pub fn style(mut self, style: PagerStyle) -> Self {
        self.model.style = style;
        self
    }

    pub fn info_text(mut self, info_text: impl Into<UiText>) -> Self {
        self.model.info_text = Some(info_text.into());
        self
    }

    pub fn info_text_opt(mut self, info_text: Option<impl Into<UiText>>) -> Self {
        self.model.info_text = info_text.map(Into::into);
        self
    }

    pub fn info_slot(mut self, info_slot: PagerInfoSlot) -> Self {
        self.model.info_slot = Some(info_slot);
        self
    }

    pub fn template_parameters(mut self, template_parameters: PagerTemplateParameters) -> Self {
        self.model.page_size_trigger_width_explicit = true;
        self.model.numeric_slot_count_explicit = true;
        self.model.template_parameters = template_parameters;
        self
    }

    /// Format the one-based page and total in the active locale. Omit to hide the indicator.
    pub fn page_indicator<U: Into<UiText>>(
        mut self,
        formatter: impl Fn(usize, usize) -> U + Send + Sync + 'static,
    ) -> Self {
        self.model.template_parameters = self.model.template_parameters.page_indicator(formatter);
        self
    }

    /// A literal formatter retained for existing callers.
    pub fn page_indicator_formatter<F>(self, formatter: F) -> Self
    where
        F: Fn(usize, usize) -> SharedString + Send + Sync + 'static,
    {
        self.page_indicator(formatter)
    }

    /// Name the navigation group for assistive technology.
    pub fn aria_label(mut self, label: impl Into<UiText>) -> Self {
        self.model.template_parameters.aria_label = Some(label.into());
        self
    }

    pub fn template(mut self, template: Arc<dyn PagerTemplate>) -> Self {
        self.model.template = template;
        self
    }

    pub fn with_template_modifier<F>(mut self, modifier: F) -> Self
    where
        F: Fn(gpui::Stateful<gpui::Div>, &PagerRenderModel<'_>) -> gpui::Stateful<gpui::Div> + Send + Sync + 'static,
    {
        self.model.template = template_with_modifier(Arc::clone(&self.model.template), modifier);
        self
    }

    pub fn theme(mut self, theme: Arc<dyn PagerTheme>) -> Self {
        self.model.theme = Some(theme.clone());
        self.model.template = Arc::new(ThemedPagerTemplate::new(theme));
        self
    }

    pub fn spawn(mut self, cx: &mut impl AppContext) -> gpui::Entity<PagerControl> {
        let callbacks = std::mem::take(&mut self.callbacks);
        let control = { cx.new(|cx| PagerControl::from_builder(self, cx)) };
        callbacks.bind(&control, cx);
        control
    }
}

pub fn new(id: impl Into<SharedString>) -> PagerBuilder {
    PagerBuilder::new(id)
}

#[cfg(test)]
mod tests {
    use super::{PagerBuilder, PagerIcons, PagerRenderModel, PagerTemplateParameters, default_pager_template};
    use gpui::SharedString;

    #[test]
    fn page_indicator_uses_template_formatter() {
        let params = PagerTemplateParameters::default()
            .page_indicator_formatter(|current, total| SharedString::from(format!("{current}/{total}")));
        let id = SharedString::from("pager");
        let model = PagerRenderModel {
            id: &id,
            current_page: 2,
            page_count: 12,
            page_size: 25,
            page_size_options: &[],
            page_size_open: false,
            page_size_active: None,
            focus_visible: false,
            enabled: true,
            style: super::PagerStyle::Minimal,
            info_text: None,
            info_slot: None,
            template_parameters: &params,
            icons: &PagerIcons::default(),
        };

        gpui::TestAppContext::single().read(|cx| {
            assert_eq!(model.page_indicator(cx).as_deref(), Some("3/12"));
            assert_eq!(model.target_name(5, cx).as_ref(), "6/12");
            let params = PagerTemplateParameters::default().page_indicator(|page, total| {
                crate::prelude::UiText::localized(move |_| format!("الصفحة {page} من {total}").into())
            });
            let localized = PagerRenderModel { template_parameters: &params, ..model };
            assert_eq!(localized.page_indicator(cx).as_deref(), Some("الصفحة 3 من 12"));
            assert_eq!(localized.target_name(5, cx).as_ref(), "الصفحة 6 من 12");
        });
    }

    #[test]
    fn numeric_slot_count_is_clamped_to_minimum() {
        let params = PagerTemplateParameters::default().numeric_slot_count(3).show_first_last(false);
        let id = SharedString::from("pager");
        let model = PagerRenderModel {
            id: &id,
            current_page: 0,
            page_count: 10,
            page_size: 10,
            page_size_options: &[],
            page_size_open: false,
            page_size_active: None,
            focus_visible: false,
            enabled: true,
            style: super::PagerStyle::Numeric,
            info_text: None,
            info_slot: None,
            template_parameters: &params,
            icons: &PagerIcons::default(),
        };

        assert_eq!(model.numeric_slot_count(), 5);
        assert!(!model.show_first_last());
    }

    #[test]
    fn with_template_modifier_wraps_template() {
        let template = default_pager_template();
        let builder = PagerBuilder::new("pager-test")
            .template(template.clone())
            .with_template_modifier(|element, _| element);

        assert!(!std::sync::Arc::ptr_eq(&builder.model.template, &template));
    }
}

#[cfg(test)]
mod icon_precedence_tests {
    use super::*;
    #[test]
    fn rtl_mirrors_horizontal_icon_pairs_only() {
        let icons = PagerIcons::default();
        let mut rtl = icons.clone();
        rtl.mirror();
        assert_eq!(rtl.first, icons.last);
        assert_eq!(rtl.previous, icons.next);
        assert_eq!(rtl.next, icons.previous);
        assert_eq!(rtl.last, icons.first);
        assert_eq!(rtl.gap, icons.gap);
        assert_eq!(rtl.page_size_open, icons.page_size_open);
        assert_eq!(rtl.page_size_closed, icons.page_size_closed);
    }

    #[test]
    fn explicit_icons_win_before_and_after_stylesheet_capture() {
        let sheet =
            crate::theme::stylesheet::CommonStylesheet::parse("[common.icons]\npager_next='arrow-right'").unwrap();
        let custom = PagerIcons { next: crate::infra::icon::IconSource::from("custom-next.svg"), ..Default::default() };
        let before = PagerBuilder::new("before").icons(custom.clone()).stylesheet(&sheet);
        let after = PagerBuilder::new("after").stylesheet(&sheet).icons(custom);
        assert_eq!(before.model.icons.next, after.model.icons.next);
        assert_eq!(before.model.icons.next.svg_path().unwrap().as_ref(), "custom-next.svg");
        let inherited = PagerBuilder::new("default").stylesheet(&sheet);
        assert_eq!(inherited.model.icons.next.lucide(), Some(lucide_svg_static::Icon::ArrowRight));
    }
}
