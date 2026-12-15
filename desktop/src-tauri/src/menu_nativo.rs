//! What Tauri's menu API cannot say, written straight on the native menu.
//!
//! Tauri only knows plain titles, and macOS paints a disabled item in a faint
//! grey: fine for an unavailable command, hard to read for the figures this
//! menu exists to show. An attributed title does not help, macOS 27 greys it
//! just the same (checked on screen). So a row that only informs carries its
//! own view, a label, which macOS neither dims nor highlights. Rows with a
//! figure are attributed titles, so that they still behave like menu items.
//!
//! `set_text` replaces an attributed title with a plain one and does not reach
//! a view, so `aplicar` has to run again after any text changes.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_app_kit::{
    NSAttributedStringAttachmentConveniences, NSColor, NSFont, NSFontAttributeName,
    NSFontWeightRegular, NSForegroundColorAttributeName, NSLineBreakMode, NSMenu, NSMenuItem,
    NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSProgressIndicator,
    NSProgressIndicatorStyle, NSTextAlignment, NSTextAttachment, NSTextField, NSTextTab, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary,
    NSMutableAttributedString, NSPoint, NSRect, NSSize, NSString,
};
use tauri::{AppHandle, Wry};

use crate::textos::{self, Idioma};

/// The id of the app's only tray icon.
pub const ID_BANDEJA: &str = "principal";

/// Section titles, in Spanish. Matched by their exact text in the app's
/// language, on disabled items only.
const TITULOS: [&str; 14] = [
    "Disco",
    "Desarrollo",
    "Memoria",
    "Análisis",
    "Lo retiene",
    "Apps con sus datos",
    "Imágenes",
    "Volúmenes: guardan datos, no se tocan",
    "De qué está hecho",
    "Instalados",
    "Vuelve solo",
    "Hay que volver a descargar",
    "No vuelve",
    "Revisar antes de borrar",
];

/// Where a figure ends, in points from the start of the title, at least. Also
/// what keeps the rows of a section the same width.
const FIN_CIFRAS: f64 = 230.0;
/// Room for a figure, and points per character of a label: generous, since a label
/// that passes the tab stop pushes its figure onto a line of its own.
const ANCHO_CIFRA: f64 = 70.0;
const PUNTOS_POR_LETRA: f64 = 7.2;

/// Where the figures of a menu end, so that its longest label still fits.
pub fn fin_cifras<'a>(titulos: impl Iterator<Item = &'a str>) -> f64 {
    let mas_largo = titulos
        .filter_map(|t| t.split_once('\t'))
        .map(|(etiqueta, _)| etiqueta.chars().count())
        .max()
        .unwrap_or(0);
    FIN_CIFRAS.max(mas_largo as f64 * PUNTOS_POR_LETRA + ANCHO_CIFRA)
}
const TAM_FUENTE: f64 = 13.0;
/// A label row, matched by eye to the items macOS draws around it.
const MARGEN_FILA: f64 = 14.0;
const ALTO_FILA: f64 = 24.0;
const LADO_PUNTO: f64 = 16.0;
/// The progress row. Its width never depends on its text, or the whole menu would
/// change width every time a name or a figure does.
const ANCHO_PROGRESO: f64 = 272.0;
const ANCHO_CIFRAS_PROGRESO: f64 = 130.0;
const ALTO_BARRA: f64 = 10.0;
const ALTO_LINEA: f64 = 17.0;
const ALTO_DETALLE: f64 = 15.0;
const TAM_DETALLE: f64 = 11.0;
const ALTO_PROGRESO: f64 = 3.0 + ALTO_BARRA + 1.0 + ALTO_DETALLE + ALTO_LINEA + 3.0;
/// What a text attachment reads as in a plain title.
const ADJUNTO: char = '\u{fffc}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estilo {
    /// A label in bold.
    Titulo,
    /// A label, as readable as the rest of the menu.
    Informativo,
    /// A menu item with a right-aligned figure, after a tab.
    ConCifra,
    /// Left to macOS.
    Normal,
}

/// How a row is drawn. Only the top level gets readable disabled rows: in a
/// submenu, grey still means what it means everywhere else, "not available".
pub fn clasificar(titulo: &str, habilitado: bool, raiz: bool) -> Estilo {
    if !habilitado && es_titulo(titulo, textos::actual()) {
        Estilo::Titulo
    } else if !habilitado && raiz {
        Estilo::Informativo
    } else if titulo.contains('\t') {
        Estilo::ConCifra
    } else {
        Estilo::Normal
    }
}

/// Whether `texto` is a section title in `idioma`.
fn es_titulo(texto: &str, idioma: Idioma) -> bool {
    TITULOS
        .iter()
        .any(|&titulo| textos::traducir(titulo, idioma) == texto)
}

fn atribuido(titulo: &str, estilo: Estilo, fin: f64) -> Option<Retained<NSAttributedString>> {
    let fuente = match estilo {
        Estilo::Normal => return None,
        Estilo::Titulo => NSFont::boldSystemFontOfSize(TAM_FUENTE),
        Estilo::Informativo => NSFont::menuFontOfSize(TAM_FUENTE),
        Estilo::ConCifra => unsafe {
            NSFont::monospacedDigitSystemFontOfSize_weight(TAM_FUENTE, NSFontWeightRegular)
        },
    };
    let mut claves: Vec<&NSAttributedStringKey> = vec![unsafe { NSFontAttributeName }];
    let mut valores: Vec<Retained<AnyObject>> = vec![fuente.into_super().into_super()];
    if estilo == Estilo::ConCifra {
        let parrafo = NSMutableParagraphStyle::new();
        let tope = unsafe {
            NSTextTab::initWithTextAlignment_location_options(
                NSTextTab::alloc(),
                NSTextAlignment::Right,
                fin,
                &NSDictionary::new(),
            )
        };
        parrafo.setTabStops(Some(&NSArray::from_retained_slice(&[tope])));
        claves.push(unsafe { NSParagraphStyleAttributeName });
        valores.push(parrafo.into_super().into_super().into());
    } else {
        claves.push(unsafe { NSForegroundColorAttributeName });
        valores.push(NSColor::labelColor().into_super().into());
    }
    let valores: Vec<&AnyObject> = valores.iter().map(|v| &**v).collect();
    let atributos = NSDictionary::from_slices(&claves, &valores);
    Some(unsafe {
        NSAttributedString::new_with_attributes(&NSString::from_str(titulo), &atributos)
    })
}

/// The row's icon inside its title. macOS 27 does not draw the image of a menu
/// item that has a submenu (checked on screen, with and without an attributed
/// title); inside the text it does, and it still follows `set_icon`.
fn con_punto(item: &NSMenuItem, texto: &NSAttributedString) -> Retained<NSAttributedString> {
    let Some(imagen) = item.image() else {
        return unsafe { Retained::retain(texto as *const _ as *mut NSAttributedString) }
            .expect("a reference is never null");
    };
    let adjunto = NSTextAttachment::new();
    adjunto.setImage(Some(&imagen));
    adjunto.setBounds(NSRect::new(
        NSPoint::new(0.0, -LADO_PUNTO / 4.0),
        NSSize::new(LADO_PUNTO, LADO_PUNTO),
    ));
    let linea = NSMutableAttributedString::new();
    linea.appendAttributedString(&NSAttributedString::attributedStringWithAttachment(
        &adjunto,
    ));
    linea.appendAttributedString(&NSAttributedString::from_nsstring(&NSString::from_str(" ")));
    linea.appendAttributedString(texto);
    linea.into_super()
}

/// The label a row already carries, if it still says `titulo`. The progress row
/// splits its text over several labels and keeps the whole of it as its tooltip.
fn ya_dice(item: &NSMenuItem, titulo: &str) -> bool {
    let vista = item.view();
    if vista
        .as_ref()
        .and_then(|v| v.toolTip())
        .is_some_and(|t| t.to_string() == titulo)
    {
        return true;
    }
    vista
        .and_then(|v| v.subviews().firstObject())
        .and_then(|e| e.downcast::<NSTextField>().ok())
        .is_some_and(|l| l.stringValue().to_string() == titulo)
}

fn poner_etiqueta(item: &NSMenuItem, texto: &NSAttributedString, mtm: MainThreadMarker) {
    let etiqueta = NSTextField::labelWithAttributedString(texto, mtm);
    etiqueta.sizeToFit();
    let tam = etiqueta.frame().size;
    etiqueta.setFrameOrigin(NSPoint::new(MARGEN_FILA, (ALTO_FILA - tam.height) / 2.0));
    let marco = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(tam.width + 2.0 * MARGEN_FILA, ALTO_FILA),
    );
    let fila = NSView::initWithFrame(mtm.alloc(), marco);
    fila.addSubview(&etiqueta);
    item.setView(Some(&fila));
}

/// What the progress row says, line by line.
pub struct FilaProgreso {
    /// Which step it is on; what is being cleaned goes on a line of its own, because
    /// names come in any length.
    pub encabezado: String,
    pub cifras: String,
    pub detalle: String,
    pub fraccion: f64,
}

/// A one-line label with a fixed frame, which cuts what does not fit.
fn linea(
    texto: &str,
    fuente: &NSFont,
    marco: NSRect,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let etiqueta = NSTextField::labelWithString(&NSString::from_str(texto), mtm);
    etiqueta.setFont(Some(fuente));
    etiqueta.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    etiqueta.setFrame(marco);
    etiqueta
}

/// Two lines of text and a determinate bar. Each call builds it again, like a label
/// whose text changed; `ya_dice` keeps it through a plain `aplicar`.
fn poner_barra(item: &NSMenuItem, titulo: &str, p: &FilaProgreso, mtm: MainThreadMarker) {
    let barra = NSProgressIndicator::initWithFrame(
        mtm.alloc(),
        NSRect::new(
            NSPoint::new(MARGEN_FILA, 3.0),
            NSSize::new(ANCHO_PROGRESO, ALTO_BARRA),
        ),
    );
    barra.setStyle(NSProgressIndicatorStyle::Bar);
    barra.setIndeterminate(false);
    barra.setMinValue(0.0);
    barra.setMaxValue(1.0);
    barra.setDoubleValue(p.fraccion.clamp(0.0, 1.0));

    let y_detalle = 3.0 + ALTO_BARRA + 1.0;
    let detalle = linea(
        &p.detalle,
        &NSFont::systemFontOfSize(TAM_DETALLE),
        NSRect::new(
            NSPoint::new(MARGEN_FILA, y_detalle),
            NSSize::new(ANCHO_PROGRESO, ALTO_DETALLE),
        ),
        mtm,
    );
    detalle.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let y_linea = y_detalle + ALTO_DETALLE;
    let ancho_encabezado = ANCHO_PROGRESO - ANCHO_CIFRAS_PROGRESO;
    let encabezado = linea(
        &p.encabezado,
        &NSFont::menuFontOfSize(TAM_FUENTE),
        NSRect::new(
            NSPoint::new(MARGEN_FILA, y_linea),
            NSSize::new(ancho_encabezado, ALTO_LINEA),
        ),
        mtm,
    );
    let fuente_cifras =
        unsafe { NSFont::monospacedDigitSystemFontOfSize_weight(TAM_FUENTE, NSFontWeightRegular) };
    let cifras = linea(
        &p.cifras,
        &fuente_cifras,
        NSRect::new(
            NSPoint::new(MARGEN_FILA + ancho_encabezado, y_linea),
            NSSize::new(ANCHO_CIFRAS_PROGRESO, ALTO_LINEA),
        ),
        mtm,
    );
    cifras.setAlignment(NSTextAlignment::Right);

    let fila = NSView::initWithFrame(
        mtm.alloc(),
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(ANCHO_PROGRESO + 2.0 * MARGEN_FILA, ALTO_PROGRESO),
        ),
    );
    fila.addSubview(&encabezado);
    fila.addSubview(&cifras);
    fila.addSubview(&detalle);
    fila.addSubview(&barra);
    fila.setToolTip(Some(&NSString::from_str(titulo)));
    item.setView(Some(&fila));
}

fn recorrer(menu: &NSMenu, raiz: bool, mtm: MainThreadMarker) {
    let titulos: Vec<String> = menu
        .itemArray()
        .iter()
        .map(|i| i.title().to_string())
        .collect();
    let fin = fin_cifras(titulos.iter().map(String::as_str));
    for item in menu.itemArray().iter() {
        let item: &NSMenuItem = &item;
        if item.isSeparatorItem() {
            continue;
        }
        if let Some(sub) = item.submenu() {
            recorrer(&sub, false, mtm);
        }
        let titulo = item.title().to_string();
        // Already formatted: the attachment shows up in the plain title, and
        // formatting it again would add a second dot. `set_text` clears it.
        if titulo.starts_with(ADJUNTO) {
            continue;
        }
        let estilo = clasificar(&titulo, item.isEnabled(), raiz);
        // A row that became clickable must lose its label: a view takes the
        // clicks and hides the submenu, and macOS would not draw the item.
        if matches!(estilo, Estilo::ConCifra | Estilo::Normal) && item.view().is_some() {
            item.setView(None);
        }
        let Some(texto) = atribuido(&titulo, estilo, fin) else {
            continue;
        };
        if estilo == Estilo::ConCifra {
            item.setAttributedTitle(Some(&con_punto(item, &texto)));
        } else if !ya_dice(item, &titulo) {
            poner_etiqueta(item, &texto, mtm);
        }
    }
}

/// Formats the whole tray menu. Call it after changing any text; safe from
/// any thread, it hops to the main one.
pub fn aplicar(app: &AppHandle<Wry>) {
    let Some(bandeja) = app.tray_by_id(ID_BANDEJA) else {
        return;
    };
    let _ = bandeja.with_inner_tray_icon(|t| {
        let (Some(mtm), Some(item)) = (MainThreadMarker::new(), t.ns_status_item()) else {
            return;
        };
        if let Some(menu) = item.menu(mtm) {
            recorrer(&menu, true, mtm);
        }
    });
}

/// `aplicar`, with the top-level row that says `titulo` drawn as the progress row.
/// It goes back to a plain row by itself when its text next changes.
pub fn aplicar_con_barra(app: &AppHandle<Wry>, titulo: &str, progreso: FilaProgreso) {
    let Some(bandeja) = app.tray_by_id(ID_BANDEJA) else {
        return;
    };
    let titulo = titulo.to_string();
    let _ = bandeja.with_inner_tray_icon(move |t| {
        let (Some(mtm), Some(item)) = (MainThreadMarker::new(), t.ns_status_item()) else {
            return;
        };
        let Some(menu) = item.menu(mtm) else {
            return;
        };
        // Before formatting the rest: otherwise the row would first get a label as
        // wide as its text, and the menu could change width for a moment.
        for fila in menu.itemArray().iter() {
            if fila.title().to_string() == titulo {
                poner_barra(&fila, &titulo, &progreso, mtm);
                break;
            }
        }
        recorrer(&menu, true, mtm);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_cifras_dejan_sitio_a_la_etiqueta_mas_larga_del_menu() {
        assert_eq!(
            fin_cifras(["Docker\t1 GB", "Sin cifra"].into_iter()),
            FIN_CIFRAS
        );
        let larga = format!("{}\t1 GB", "x".repeat(60));
        let fin = fin_cifras([larga.as_str(), "Docker\t1 GB"].into_iter());
        assert!(fin > 60.0 * 7.0 + 50.0, "{fin}");
    }

    #[test]
    fn los_titulos_de_seccion_solo_cuentan_si_no_son_clicables() {
        assert_eq!(clasificar("Disco", false, true), Estilo::Titulo);
        assert_eq!(clasificar("Disco", true, true), Estilo::Normal);
    }

    #[test]
    fn los_titulos_de_seccion_se_reconocen_en_ingles() {
        assert!(es_titulo("Disk", Idioma::En));
        assert!(!es_titulo("Disco", Idioma::En));
        for t in TITULOS {
            assert!(textos::tiene_ingles(t), "{t}");
        }
    }

    #[test]
    fn lo_informativo_se_lee_arriba_pero_en_un_submenu_gris_sigue_siendo_gris() {
        assert_eq!(
            clasificar("6,9 GB libres", false, true),
            Estilo::Informativo
        );
        assert_eq!(
            clasificar("Motor no encontrado", false, false),
            Estilo::Normal
        );
        assert_eq!(clasificar("Analizar ahora", true, true), Estilo::Normal);
    }

    #[test]
    fn una_cifra_se_alinea_en_cualquier_fila_que_se_pueda_pulsar() {
        assert_eq!(clasificar("Docker\t40 GB", true, true), Estilo::ConCifra);
        assert_eq!(
            clasificar("Cache de npm…\t6,6 GB", true, false),
            Estilo::ConCifra
        );
    }
}
