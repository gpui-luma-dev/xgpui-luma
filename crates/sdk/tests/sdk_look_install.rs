//! Its own test binary: installing a look is process-wide.

use gpui::{AnyElement, App, Div, Stateful, Window};
use xgpui_luma::controls::button::StyledButtonTemplate;
use xgpui_luma::controls::button_family::ButtonFamilyRole;
use xgpui_luma::controls::tree_view::{FlatTreeNode, TreeViewRenderModel, TreeViewTemplate, TreeViewTemplateHandlers};
use xgpui_luma::look::SdkLook;
use xgpui_luma::style::{PartRead, StyleBinding};
use xgpui_luma::theme::{InteractionState, ThemeMode};

/// A custom tree-view template that leaves `drop_color` to the trait.
struct CustomTree;

impl TreeViewTemplate<()> for CustomTree {
    fn render(&self, _: &TreeViewRenderModel<'_>, _: AnyElement, _: &mut Window, _: &mut App) -> Stateful<Div> {
        unimplemented!("only the drop color is read")
    }

    fn render_node(
        &self,
        _: &FlatTreeNode<'_, ()>,
        _: TreeViewTemplateHandlers,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        unimplemented!("only the drop color is read")
    }
}

/// What controls built without a template or theme draw with.
#[test]
fn controls_without_a_template_follow_the_installed_look() {
    // Built before the install, as the cached default templates may be.
    let binding = StyleBinding::sdk("card");
    let template = StyledButtonTemplate::<()>::sdk();
    let read = || {
        let face = template.resolve_face(ButtonFamilyRole::Text, InteractionState::default(), 1.0);
        (
            binding.resolve(&[], 1.0).root().color("background"),
            face.root().color("background"),
            CustomTree.drop_color(),
        )
    };
    let light = read();

    let look = SdkLook::new(ThemeMode::Dark);
    assert_eq!(read(), light, "a look changes nothing until it is installed");
    look.install();
    let dark = read();
    assert_ne!(dark.0, light.0);
    assert_ne!(dark.1, light.1);
    assert_ne!(dark.2, light.2);

    look.set_mode(ThemeMode::Light);
    assert_eq!(read(), light);
}
