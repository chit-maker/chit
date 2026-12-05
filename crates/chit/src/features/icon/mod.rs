//! `{icon name}`: a small picture in the line, sized to the text.

use std::rc::Rc;

use crate::diag::{self, Diag, Span};
use crate::draw::draw_items;
use crate::features::{image, opt, pos, Applies, Call, Feature, How, Kind, Opt, Provided, Ty};
use crate::layout::{CellFont, Cx, Inline, Item, Look};
use crate::plan::why::{self, Reason};
use crate::raster::Bitmap;

pub struct Icon;

const OPTS: &[Opt] = &[pos(
    "name",
    Ty::Text,
    "The icon: looks up the definition `icon.name`.",
)
.def("icon")];

const PROVIDES: &[Provided] = &[Provided {
    opt: opt(
        "icon",
        Ty::Text,
        None,
        "An icon before the content: at the start of a block, or just before an item.",
    ),
    on: Applies::Text,
    how: How::Before,
}];

impl Feature for Icon {
    fn name(&self) -> &'static str {
        "icon"
    }
    fn doc(&self) -> &'static str {
        include_str!("icon.md")
    }
    fn kind(&self) -> Kind {
        Kind::Item
    }
    fn summary(&self) -> &'static str {
        "A small picture in the line, as tall as the text around it."
    }
    fn options(&self) -> &'static [Opt] {
        OPTS
    }
    fn provides(&self) -> &'static [Provided] {
        PROVIDES
    }
    fn layout(&self, call: &Call, cx: &mut Cx) {
        if !call.args.has("name") {
            cx.diag(Diag::error(
                diag::MISSING_REQUIRED,
                call.span.clone(),
                "`icon` needs a name: `{icon tick}`",
            ));
            return;
        }
        let look = cx.look();
        let h = look.cell_h();
        if let Some(b) = icon_bitmap(&call.children, h, cx, &call.span) {
            cx.inline(Inline::Pic(Rc::new(b), look, crate::layout::PicKind::Icon));
        }
    }
}

/// The picture an icon's definition draws, scaled to `height` dots: its
/// `{image}`, scaled to the height, with any `{draw …}` items drawn over it;
/// or, with no image, the drawings in a `height`-dot square. Inside an
/// icon `%` is of that picture, and the default stroke grows with the text.
pub fn icon_bitmap(items: &[Item], height: usize, cx: &mut Cx, span: &Span) -> Option<Bitmap> {
    let drawn = without_images(items);
    let draws = has_drawing(&drawn, cx);
    let mut b = match find_image(items) {
        Some(img) => {
            let max = cx.width;
            let natural = image::bitmap(img, cx, None, None, usize::MAX / 4, true)?;
            if natural.h % 24 != 0 && !natural.h.is_multiple_of(height.max(1)) {
                cx.diag(Diag::hint(
                    diag::ICON_SIZE,
                    span.clone(),
                    format!(
                        "icon is {} dots high; a multiple of 24 stays crisp",
                        natural.h
                    ),
                ));
            }
            let w = (natural.w * height).div_ceil(natural.h.max(1));
            image::bitmap(img, cx, Some(w), Some(height), max, true)?
        }
        None if draws => Bitmap::new(height.max(1), height.max(1)),
        // No definition at all: the unknown name has been reported already.
        None if items.is_empty() => return None,
        None => {
            cx.diag(
                Diag::error(
                    diag::BAD_IMAGE,
                    span.clone(),
                    "this icon's definition has no `{image}` or `{draw …}` in it",
                )
                .help("draw it with `{draw …}` items, as in a canvas, or give it an `{image}`"),
            );
            return None;
        }
    };
    if draws {
        let was = (cx.in_canvas, cx.default_stroke);
        cx.in_canvas = true;
        // 2 dots at `1x`, the usual stroke, scaled with the text.
        cx.default_stroke = Some(2.0 * height as f64 / 24.0);
        draw_items(&drawn, &mut b, cx);
        (cx.in_canvas, cx.default_stroke) = was;
    }
    Some(b)
}

/// One Font A character cell defined with `ESC &`: 12 columns of 24 dots,
/// each column 3 bytes, top byte first, the top dot in the high bit.
pub type Cell = [u8; 36];

/// An icon as user-defined characters (`ESC &`) in Font A: its 12x24
/// cells, left to right, defined at `1x` and doubled by the size command
/// (`GS !`) as the printer's own characters are. `None` for a blank cell,
/// which a space prints. Only when that comes out dot for dot as the
/// icon is drawn; otherwise the reason it stays a picture.
pub fn cells(bmp: &Bitmap, look: &Look) -> Result<Vec<Option<Cell>>, Reason> {
    if look.font != CellFont::A {
        return Err(Reason::new(why::ICON, "icon"));
    }
    if look.force_raster {
        return Err(Reason::new(why::RASTER_ALWAYS, "raster=always"));
    }
    let (sw, sh) = (look.size.0 as usize, look.size.1 as usize);
    if bmp.h != 24 * sh || bmp.w == 0 || !bmp.w.is_multiple_of(12 * sw) {
        return Err(Reason::new(
            why::ICON,
            format!(
                "icon {}x{} dots, not whole 12x24 characters at {sw}x{sh}",
                bmp.w, bmp.h
            ),
        ));
    }
    // The `1x` drawing: every `sw`th column and `sh`th row.
    let mut one = Bitmap::new(bmp.w / sw, 24);
    for y in 0..24 {
        for x in 0..one.w {
            one.set(x as i64, y as i64, bmp.get(x * sw, y * sh));
        }
    }
    if (sw, sh) != (1, 1) && one.scaled(sw, sh) != *bmp {
        return Err(Reason::new(
            why::ICON,
            format!("icon at {sw}x{sh}: not its 1x drawing doubled"),
        ));
    }
    Ok((0..one.w / 12)
        .map(|c| {
            let mut cell = [0u8; 36];
            for x in 0..12 {
                for y in 0..24 {
                    if one.get(c * 12 + x, y) {
                        cell[x * 3 + y / 8] |= 0x80 >> (y % 8);
                    }
                }
            }
            cell.iter().any(|&b| b != 0).then_some(cell)
        })
        .collect())
}

/// The definition without its `{image}`, which isn't drawn like the rest.
fn without_images(items: &[Item]) -> Vec<Item> {
    items
        .iter()
        .filter(|i| !matches!(i, Item::Call(c) if c.name == "image"))
        .map(|i| match i {
            Item::Seal(inner) => Item::Seal(without_images(inner)),
            other => other.clone(),
        })
        .collect()
}

/// Does the definition draw anything (a call of a feature that draws)?
fn has_drawing(items: &[Item], cx: &Cx) -> bool {
    items.iter().any(|i| match i {
        Item::Call(c) => cx
            .env
            .registry
            .get(c.name)
            .is_some_and(|f| f.drawer().is_some()),
        Item::Seal(inner) => has_drawing(inner, cx),
        _ => false,
    })
}

fn find_image(items: &[Item]) -> Option<&Call> {
    for i in items {
        match i {
            Item::Call(c) if c.name == "image" => return Some(c),
            Item::Seal(inner) => {
                if let Some(c) = find_image(inner) {
                    return Some(c);
                }
            }
            _ => {}
        }
    }
    None
}
