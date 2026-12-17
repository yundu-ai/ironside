use ironside_core::component::{Event, EventPropagation, PointerEventKind};
use ironside_core::types::Error;
use ironside_core::widget::{Widget, WidgetTree};

use crate::WidgetMap;

use super::reconcile::MountedEntry;

pub(crate) fn dispatch_event(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    event: Event,
) -> Result<(), Error> {
    let bubbles = !matches!(
        &event,
        Event::Pointer(p) if matches!(p.kind, PointerEventKind::Enter | PointerEventKind::Leave)
    );
    dispatch_event_inner(widget_tree, mounted, event, bubbles)
}

pub(crate) fn dispatch_event_direct(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    event: Event,
) -> Result<(), Error> {
    dispatch_event_inner(widget_tree, mounted, event, false)
}

fn dispatch_event_inner(
    widget_tree: Option<&WidgetTree>,
    mounted: &WidgetMap<MountedEntry>,
    event: Event,
    bubbles: bool,
) -> Result<(), Error> {
    let Some(target_id) = event.target_widget_id() else {
        return Ok(());
    };

    let Some(tree) = widget_tree.filter(|tree| tree.get(target_id).is_some()) else {
        return Err(Error::WidgetError(format!(
            "widget {:?} not found",
            target_id
        )));
    };

    let mut current = Some(target_id);
    while let Some(widget_id) = current {
        if let Some(entry) = mounted.get(&widget_id) {
            let mut stopped = false;
            for handler in &entry.event_handlers {
                if handler(&event) == EventPropagation::Stop {
                    stopped = true;
                }
            }
            if stopped {
                break;
            }
        }
        if !bubbles {
            break;
        }
        current = tree.get(widget_id).and_then(Widget::parent);
    }

    Ok(())
}
