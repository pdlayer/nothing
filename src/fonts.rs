//! Bundled typefaces: Geist for the interface, Geist Mono for figures and
//! Old Standard TT for headings. They are copied to the cache once and
//! registered with the window's Pango font map, so nothing has to be
//! installed system-wide.

use gtk::glib;
use gtk::pango::prelude::*;
use gtk::prelude::*;

const FONTS: &[(&str, &[u8])] = &[
    (
        "Geist-Variable.ttf",
        include_bytes!("../assets/fonts/Geist-Variable.ttf"),
    ),
    (
        "GeistMono-Variable.ttf",
        include_bytes!("../assets/fonts/GeistMono-Variable.ttf"),
    ),
    (
        "OldStandardTT-Regular.ttf",
        include_bytes!("../assets/fonts/OldStandardTT-Regular.ttf"),
    ),
    (
        "OldStandardTT-Bold.ttf",
        include_bytes!("../assets/fonts/OldStandardTT-Bold.ttf"),
    ),
    (
        "OldStandardTT-Italic.ttf",
        include_bytes!("../assets/fonts/OldStandardTT-Italic.ttf"),
    ),
];

/// Registers the bundled fonts with the font map `widget` renders with.
/// Call it before the window's children are built.
pub fn install(widget: &impl IsA<gtk::Widget>) {
    let Some(map) = widget.pango_context().font_map() else {
        return;
    };
    let directory = glib::user_cache_dir().join("nothing-browser/fonts");
    if let Err(error) = std::fs::create_dir_all(&directory) {
        eprintln!("Could not prepare the font cache: {error}");
        return;
    }
    for (name, data) in FONTS {
        let path = directory.join(name);
        let current = std::fs::read(&path).is_ok_and(|existing| existing == *data);
        if !current {
            let written = tempfile::NamedTempFile::new_in(&directory).and_then(|file| {
                std::fs::write(file.path(), data)?;
                file.persist(&path).map(|_| ()).map_err(|error| error.error)
            });
            if let Err(error) = written {
                eprintln!("Could not write {name}: {error}");
                continue;
            }
        }
        if let Err(error) = map.add_font_file(&path) {
            eprintln!("Could not load {name}: {error}");
        }
    }
}
