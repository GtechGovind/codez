//! Task lists in replies, `- [x] done` and `- [ ] open`: their check boxes, with how many are done below.

use gpui_kit::{
    App, ElementId, IntoElement, SharedString, Window,
    component::text::{
        MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView,
        markdown_ast::{List, Node},
    },
    div,
    prelude::*,
    px,
};

use crate::{
    theme::{colors, tokens::scaled},
    ui::{IconName, icon},
};

const NAME: &str = "task-list";

/// Finds the task lists in a reply.
pub struct Tasks;

/// A list of tasks. `done` of `total` are checked.
struct TaskList {
    markdown: SharedString,
    done: usize,
    total: usize,
}

impl MarkdownPlugin for Tasks {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let Node::List(list) = node else { return None };
        let (done, total) = count(list)?;
        let markdown: SharedString = cx.node_source(node)?.to_owned().into();
        Some(MarkdownNode::new(NAME, TaskList { markdown: markdown.clone(), done, total }).markdown(markdown))
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(tasks) = node.data::<TaskList>() else { return div() };
        let id = ElementId::from(("task-list", node.source_range().map_or(0, |range| range.start)));
        let quiet = colors(cx).secondary;
        let summary = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .mt(px(4.0))
            .text_size(scaled(12.0))
            .line_height(scaled(16.0))
            .text_color(quiet)
            .debug_selector(|| "task-progress".into())
            .when(tasks.done == tasks.total, |summary| {
                summary.child(icon(IconName::Check, 12.0, colors(cx).done))
            })
            .child(progress(tasks.done, tasks.total));
        div().child(TextView::markdown(id, tasks.markdown.clone()).selectable(true)).child(summary)
    }
}

/// How many items of a list are checked, and how many have a check box. `None` if no item has one.
fn count(list: &List) -> Option<(usize, usize)> {
    let checks = list.children.iter().filter_map(|item| match item {
        Node::ListItem(item) => item.checked,
        _ => None,
    });
    let (done, total) =
        checks.fold((0, 0), |(done, total), checked| (done + usize::from(checked), total + 1));
    (total > 0).then_some((done, total))
}

/// "1 of 3 done".
fn progress(done: usize, total: usize) -> String {
    format!("{done} of {total} done")
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::text::markdown_ast::ListItem;

    use super::*;

    fn list(checks: &[Option<bool>]) -> List {
        let item = |checked: &Option<bool>| {
            Node::ListItem(ListItem { children: vec![], position: None, spread: false, checked: *checked })
        };
        List {
            children: checks.iter().map(item).collect(),
            position: None,
            ordered: false,
            start: None,
            spread: false,
        }
    }

    #[test]
    fn the_checked_tasks_are_counted() {
        assert_eq!(count(&list(&[Some(true), Some(false), Some(false)])), Some((1, 3)));
        assert_eq!(count(&list(&[None, None])), None);
        assert_eq!(progress(1, 3), "1 of 3 done");
    }
}
