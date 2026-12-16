use shanami_prototypes::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::slint! {
    export component List inherits Window {
        title: "Shanami — T04";
        width:840px;
        height:640px;
        background:white;
        in property <[string]> rows;
        in property <[float]> graph;
        in property <bool> marker;
        callback advance(int);
        forward-focus: keyboard;
        keyboard := FocusScope {
            key-pressed(event) => {
                if (event.text == Key.DownArrow) { root.advance(1); return accept; }
                if (event.text == Key.UpArrow) { root.advance(-1); return accept; }
                return reject;
            }
        }
        Rectangle {
            x:0px; y:0px; width:16px; height:16px;
            background:root.marker ? #c02030 : black;
        }
        for value[i] in root.graph : Rectangle {
            x:24px + i * 13px;
            y:92px - self.height;
            height:88px * value;
            width:11px;
            background:#c02030;
        }
        for row[i] in root.rows : Text {
            x:24px; y:100px + i * 22px;
            height:22px;
            font-size:14px; font-family:"Consolas"; color:black;
            text:row;
        }
        TouchArea {
            scroll-event(event) => {
                root.advance(event.delta-y < 0px ? 1 : -1);
                return accept;
            }
        }
    }
}

fn display(window: &List, data: &Workload) {
    window.set_rows(ModelRc::new(VecModel::from(
        data.view()
            .iter()
            .map(|s| SharedString::from(s.as_str()))
            .collect::<Vec<_>>(),
    )));
    window.set_marker(data.marker());
}
fn main() -> Result<(), slint::PlatformError> {
    let data = Workload::load(std::env::args_os().nth(1).unwrap());
    let window = List::new()?;
    window.set_graph(ModelRc::new(VecModel::from(data.graph.to_vec())));
    display(&window, &data);
    let weak = window.as_weak();
    let data = std::cell::RefCell::new(data);
    window.on_advance(move |step| {
        let mut data = data.borrow_mut();
        data.advance(step as isize);
        if let Some(window) = weak.upgrade() {
            display(&window, &data);
        }
    });
    window.run()
}
