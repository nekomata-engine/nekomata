//! The **image** itself for a code editor that can draw it: beside the
//! completion list while its name is selected, and on hover over a name
//! already written (#542).
//!
//! Only for a code editor whose plug-in asks, because one that can't draw
//! a picture shows its data as text. The files are read at each request,
//! so a changed image or **palette** needs no notice.

use base64::Engine;
use gen_lsp_types as lt;
use sola_raylib::consts::PixelFormat;
use sola_raylib::prelude::Image;

use super::completion::{self, Asset};
use super::documents::Documents;
use super::project::Project;
use super::uri;
use crate::vfs::{FsBacked, VirtualFs};

/// The room a picture gets, in pixels. VS Code doesn't shrink a wider one:
/// it shows its left part.
const ROOM: (i32, i32) = (320, 180);

/// VS Code cuts longer Markdown, and then shows the data as text.
const LONGEST_MARKDOWN: usize = 99_000;

/// The longest side of an image that is decoded for its picture: a small
/// file can hold more pixels than fit in memory.
const LONGEST_SIDE: u32 = 4096;

/// What a listed name carries for [`resolve`], whose request names no
/// document.
#[derive(serde::Serialize, serde::Deserialize)]
struct Listed {
    /// The file the name was listed for.
    uri: lt::Uri,
    image: String,
}

/// The `data` of the listed `image`.
pub(super) fn listed(uri: &lt::Uri, image: &str) -> Option<serde_json::Value> {
    let listed = Listed {
        uri: uri.clone(),
        image: image.into(),
    };
    serde_json::to_value(listed).ok()
}

/// The selected `item` with its picture, when it is an image that can be
/// read.
pub(super) fn resolve(mut item: lt::CompletionItem) -> lt::CompletionItem {
    let picture = || {
        let listed: Listed = serde_json::from_value(item.data.clone()?).ok()?;
        let project = Project::of(&uri::to_path(&listed.uri)?)?;
        markdown(&project, &listed.image)
    };
    if let Some(picture) = picture() {
        item.documentation = Some(in_markdown(picture).into());
    }
    item
}

/// The file and the picture of the image whose name is at the asked place.
pub(super) fn hover(documents: &Documents, params: &lt::HoverParams) -> Option<lt::Hover> {
    let at = &params.text_document_position_params;
    let (project, text) = documents.in_project(&at.text_document.uri)?;
    let string = completion::asset_string(text, at.position)?;
    if !matches!(string.asset, Asset::Image) {
        return None;
    }
    let (name, file) = string
        .asset
        .files(&project)
        .into_iter()
        .find(|(name, _)| string.names(name))?;
    let mut shown = format!("`{file}`");
    if let Some(picture) = markdown(&project, &name) {
        shown = format!("{shown}\n\n{picture}");
    }
    Some(lt::Hover::new(
        in_markdown(shown).into(),
        Some(string.range()),
    ))
}

fn in_markdown(value: String) -> lt::MarkupContent {
    lt::MarkupContent::new(lt::MarkupKind::Markdown, value)
}

/// The project's image `name` as the game draws it, as Markdown. `None`
/// when it can't be read.
fn markdown(project: &Project, name: &str) -> Option<String> {
    let files = FsBacked::from_project_dir(project.root().to_path_buf());
    let bytes = files.read_image(name)?;
    let (width, height) = crate::images::png_size(&bytes)?;
    if width.max(height) > LONGEST_SIDE {
        return None;
    }
    let mut image = Image::load_image_from_mem(".png", &bytes).ok()?;
    // First: scaled as grayscale, some colors come out one too dark.
    image.set_format(PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8);
    let file = format!("images/{name}.png");
    let palettes = crate::assets::read_palettes(&files);
    // Smaller until it's short enough: noise and photos hardly compress.
    let rooms = std::iter::successors(Some(ROOM), |(w, h)| Some((w * 3 / 4, h * 3 / 4)));
    rooms
        .take_while(|room| room.1 > 0)
        .map(|room| {
            let mut picture = image.clone();
            let (width, height) = size_in(room, (image.width, image.height));
            picture.resize_nn(width, height);
            // The nearest pixel keeps its color, so the palette edits find
            // it. Their warnings are the game's to give.
            crate::assets::compose_image(&palettes, &file, &mut picture, None);
            let png = picture.export_image_to_memory(".png").ok()?;
            let data = base64::prelude::BASE64_STANDARD.encode(&png[..]);
            Some(format!("![](data:image/png;base64,{data})"))
        })
        .find(|made| made.as_ref().is_none_or(|m| m.len() <= LONGEST_MARKDOWN))?
}

/// The size to draw an image of `size` at in `room`: a whole number of
/// times larger, so that its pixels stay square, or small enough to fit.
fn size_in(room: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let (width, height) = size;
    let times = (room.0 / width).min(room.1 / height);
    if times >= 1 {
        return (width * times, height * times);
    }
    if width * room.1 > height * room.0 {
        (room.0, (height * room.0 / width).max(1))
    } else {
        ((width * room.1 / height).max(1), room.1)
    }
}
