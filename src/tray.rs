//! Icon in the top bar (StatusNotifierItem, shown by GNOME's AppIndicator
//! extension and by KDE). A click brings the window to the front; the menu
//! shows it or quits through the window, so a recording is closed
//! properly and unsaved cuts are asked about.
//!
//! Written from the freedesktop/KDE StatusNotifierItem and dbusmenu
//! specifications. Nothing happens if no host is running.

use crate::i18n::tr;
use gtk4::{
    self as gtk, gio,
    glib::{self, Variant},
    prelude::*,
};
use std::collections::HashMap;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const SHOW: i32 = 1;
const QUIT: i32 = 2;

const INTERFACES: &str = r#"<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="WindowId" type="i" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <method name="Activate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
    <method name="ContextMenu"><arg name="x" type="i" direction="in"/><arg name="y" type="i" direction="in"/></method>
    <method name="Scroll"><arg name="delta" type="i" direction="in"/><arg name="orientation" type="s" direction="in"/></method>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
    <method name="GetLayout">
      <arg name="parentId" type="i" direction="in"/>
      <arg name="recursionDepth" type="i" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="revision" type="u" direction="out"/>
      <arg name="layout" type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg name="ids" type="ai" direction="in"/>
      <arg name="propertyNames" type="as" direction="in"/>
      <arg name="properties" type="a(ia{sv})" direction="out"/>
    </method>
    <method name="Event">
      <arg name="id" type="i" direction="in"/>
      <arg name="eventId" type="s" direction="in"/>
      <arg name="data" type="v" direction="in"/>
      <arg name="timestamp" type="u" direction="in"/>
    </method>
    <method name="AboutToShow">
      <arg name="id" type="i" direction="in"/>
      <arg name="needUpdate" type="b" direction="out"/>
    </method>
  </interface>
</node>"#;

/// The application icon as ARGB pixels, the form StatusNotifierItem uses.
fn pixmap() -> Vec<(i32, i32, Vec<u8>)> {
    let svg = include_bytes!("../packaging/io.github.markhawks.FalcoRecorder.svg");
    let Ok(img) = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(&svg[..])) else {
        return vec![];
    };
    [22, 32, 48]
        .into_iter()
        .filter_map(|n| {
            let p = img.scale_simple(n, n, gtk::gdk_pixbuf::InterpType::Hyper)?;
            let p = if p.has_alpha() {
                p
            } else {
                p.add_alpha(false, 0, 0, 0).ok()?
            };
            let (w, h, stride) = (p.width(), p.height(), p.rowstride() as usize);
            let bytes = p.read_pixel_bytes();
            let mut argb = Vec::with_capacity((w * h * 4) as usize);
            for row in bytes.chunks(stride).take(h as usize) {
                for px in row[..w as usize * 4].as_chunks::<4>().0 {
                    argb.extend([px[3], px[0], px[1], px[2]]);
                }
            }
            Some((w, h, argb))
        })
        .collect()
}

fn item_props(id: i32) -> HashMap<String, Variant> {
    let label = match id {
        SHOW => tr("Show FalcoRecorder", "Mostra FalcoRecorder"),
        QUIT => tr("Quit", "Esci"),
        _ => return HashMap::from([("children-display".into(), "submenu".to_variant())]),
    };
    HashMap::from([("label".into(), label.to_variant())])
}

fn layout() -> Variant {
    let children: Vec<Variant> = [SHOW, QUIT]
        .into_iter()
        .map(|id| Variant::from_variant(&(id, item_props(id), Vec::<Variant>::new()).to_variant()))
        .collect();
    (1u32, (0i32, item_props(0), children)).to_variant()
}

/// Kept by the window: the icon goes away with it.
pub struct Tray {
    conn: gio::DBusConnection,
    ids: Vec<gio::RegistrationId>,
    watch: Option<gio::WatcherId>,
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(w) = self.watch.take() {
            gio::bus_unwatch_name(w);
        }
        for id in self.ids.drain(..) {
            let _ = self.conn.unregister_object(id);
        }
    }
}

pub fn register(win: &gtk::ApplicationWindow) -> Result<Tray, glib::Error> {
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let node = gio::DBusNodeInfo::for_xml(INTERFACES)?;
    let item = node
        .lookup_interface("org.kde.StatusNotifierItem")
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface"))?;
    let menu = node
        .lookup_interface("com.canonical.dbusmenu")
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface"))?;
    let icon = pixmap();
    let show = {
        let w = win.downgrade();
        move || {
            if let Some(w) = w.upgrade() {
                w.present();
            }
        }
    };
    let quit = {
        let w = win.downgrade();
        move || {
            if let Some(w) = w.upgrade() {
                w.present();
                w.close();
            }
        }
    };
    let s = show.clone();
    let item_id = conn
        .register_object(ITEM_PATH, &item)
        .method_call(move |_, _, _, _, method, _, inv| {
            if matches!(method, "Activate" | "SecondaryActivate") {
                s();
            }
            inv.return_value(None);
        })
        .property(move |_, _, _, _, prop| match prop {
            "Category" => "ApplicationStatus".to_variant(),
            "Id" => "falcorecorder".to_variant(),
            "Title" | "ToolTipTitle" => "FalcoRecorder".to_variant(),
            "Status" => "Active".to_variant(),
            "WindowId" => 0i32.to_variant(),
            "IconName" => "".to_variant(),
            "IconPixmap" => icon.to_variant(),
            "ToolTip" => ("", Vec::<(i32, i32, Vec<u8>)>::new(), "FalcoRecorder", "").to_variant(),
            "ItemIsMenu" => false.to_variant(),
            "Menu" => glib::variant::ObjectPath::try_from(MENU_PATH)
                .expect("valid path")
                .to_variant(),
            _ => Variant::from_none(glib::VariantTy::VARIANT),
        })
        .build()?;
    let menu_id = conn
        .register_object(MENU_PATH, &menu)
        .method_call(move |_, _, _, _, method, params, inv| match method {
            "GetLayout" => inv.return_value(Some(&layout())),
            "GetGroupProperties" => {
                let ids: Vec<i32> = params.child_value(0).get().unwrap_or_default();
                let v: Vec<(i32, HashMap<String, Variant>)> =
                    ids.into_iter().map(|id| (id, item_props(id))).collect();
                inv.return_value(Some(&(v,).to_variant()));
            }
            "Event" => {
                let id: i32 = params.child_value(0).get().unwrap_or(0);
                let what: String = params.child_value(1).get().unwrap_or_default();
                if what == "clicked" {
                    match id {
                        SHOW => show(),
                        QUIT => quit(),
                        _ => {}
                    }
                }
                inv.return_value(None);
            }
            "AboutToShow" => inv.return_value(Some(&(false,).to_variant())),
            _ => inv.return_value(None),
        })
        .property(|_, _, _, _, prop| match prop {
            "Version" => 3u32.to_variant(),
            _ => "normal".to_variant(),
        })
        .build()?;
    // Register with the host now and whenever it (re)appears, e.g. when
    // the GNOME extension is switched on after the program started.
    let own = conn
        .unique_name()
        .map(|n| n.to_string())
        .unwrap_or_default();
    let watch = gio::bus_watch_name_on_connection(
        &conn,
        WATCHER,
        gio::BusNameWatcherFlags::NONE,
        move |c, _, _| {
            c.call(
                Some(WATCHER),
                "/StatusNotifierWatcher",
                WATCHER,
                "RegisterStatusNotifierItem",
                Some(&(own.as_str(),).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
                |r| {
                    if let Err(e) = r {
                        eprintln!("top bar icon: {e}");
                    }
                },
            );
        },
        |_, _| {},
    );
    Ok(Tray {
        conn,
        ids: vec![item_id, menu_id],
        watch: Some(watch),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    type Item = (i32, HashMap<String, Variant>, Vec<Variant>);

    #[test]
    fn menu_layout_has_the_shape_hosts_expect() {
        let l = layout();
        assert_eq!(l.type_().as_str(), "(u(ia{sv}av))");
        let (rev, (root, _, kids)): (u32, Item) = l.get().unwrap();
        assert_eq!((rev, root, kids.len()), (1, 0, 2));
        let first = kids[0].as_variant().unwrap();
        let (id, props, _): Item = first.get().unwrap();
        assert_eq!(id, SHOW);
        assert!(props.contains_key("label"));
    }

    #[test]
    fn icon_is_argb_at_several_sizes() {
        let p = pixmap();
        assert!(!p.is_empty(), "SVG loader missing?");
        for (w, h, px) in &p {
            assert_eq!(px.len(), (w * h * 4) as usize);
        }
        // Not fully transparent.
        assert!(p[0].2.chunks(4).any(|c| c[0] > 0));
    }
}
