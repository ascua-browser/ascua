//! Paleta de comandos (Ctrl+K / Ctrl+Shift+P): un campo y una lista con las
//! pestañas abiertas, los comandos, marcadores, historial y la dirección escrita.

use std::collections::HashSet;

use eframe::egui;
use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::adblock;
use crate::app::{Action, AscuaApp};
use crate::asistente::{Ajuste, admite_pagina, pregunta_sobre};
use crate::fuzzy::{contiene, puntos_comando, puntos_texto, resaltado};
use crate::i18n::{self, Idioma, Texto, t};
use crate::motor;
use crate::storage::Storage;
use crate::tabs::{Tab, TabGroup};
use crate::ui::asistente::Intencion;
use crate::ui::columna::pintar_sitio;
use crate::ui::dibujo;
use crate::ui::theme::{
    AMBAR, BRASA, ICON_ADD, ICON_ASSISTANT, ICON_BACK, ICON_CLOSE, ICON_COLUMN, ICON_COMMANDS,
    ICON_DOWNLOAD, ICON_ENTER, ICON_FORWARD, ICON_HISTORY, ICON_OPEN_OUT, ICON_PIN, ICON_REFRESH,
    ICON_SEARCH, ICON_SETTINGS, ICON_SHIELD, ICON_STAR, INK, PALETA_BORDE, PALETA_FONDO,
    SURFACE_FIELD, TEXT_PRIVATE, TEXT_SOFT, VELO_BORDE, VELO_CENTRO, mezcla, peso_negrita,
};
use crate::util::{es_busqueda, short_host, url_from_input};

/// Ancho máximo de la caja.
const ANCHO_PALETA: f32 = 680.0;
const ALTO_FILA: f32 = 32.0;
const ALTO_SECCION: f32 = 26.0;
/// Hueco hasta el borde de la página por arriba.
const ARRIBA: f32 = 44.0;
/// Coincidencias máximas de marcadores y de historial.
const MAX_GUARDADAS: usize = 5;

/// Estado de la paleta dentro de `AscuaApp`.
#[derive(Default)]
pub(crate) struct Paleta {
    pub(crate) abierta: bool,
    pub(crate) consulta: String,
    /// Fila elegida con las flechas o el ratón; None = la de por defecto.
    seleccion: Option<usize>,
    /// En el próximo frame: llevar la fila seleccionada a la vista.
    desplazar: bool,
    /// En el próximo frame: poner el foco en el campo.
    enfocar: bool,
}

/// Sección de la lista, en el orden en que se muestran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seccion {
    Pestanas,
    Comandos,
    Marcadores,
    Historial,
    Direccion,
    /// Preguntar lo escrito al asistente: lo último, para no estorbar.
    Asistente,
}

impl Seccion {
    fn titulo(self) -> Option<Texto> {
        match self {
            Seccion::Comandos => Some(Texto::Comandos),
            Seccion::Pestanas => Some(Texto::PestanasAbiertas),
            Seccion::Marcadores => Some(Texto::Marcadores),
            Seccion::Historial => Some(Texto::Historial),
            Seccion::Direccion | Seccion::Asistente => None,
        }
    }
}

/// Lo que hace una fila al elegirla.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Orden {
    NuevaPestana,
    NuevaPrivada,
    CerrarPestana,
    /// Fijar o desfijar la pestaña activa.
    AlternarFijada,
    /// Silenciar la pestaña activa o quitarle el silencio.
    AlternarSilencio,
    Recargar,
    Atras,
    Adelante,
    Historial,
    Marcadores,
    AlternarMarcador,
    Ajustes,
    Descargas,
    AlternarBloqueo,
    AlternarColumna,
    NavegadorExterno,
    /// Instalar la versión descargada.
    Actualizar,
    ActivarPestana(usize),
    /// Abrir una dirección en la pestaña actual.
    Abrir(String),
    AbrirAsistente,
    /// Preguntar al asistente por la dirección de la página activa.
    PreguntarPagina,
    CambiarAsistente,
    /// Preguntar al asistente lo escrito.
    Preguntar(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Fila {
    pub(crate) seccion: Seccion,
    pub(crate) etiqueta: String,
    /// Texto atenuado tras la etiqueta (host o dirección).
    pub(crate) detalle: String,
    pub(crate) atajo: &'static str,
    pub(crate) privada: bool,
    pub(crate) orden: Orden,
    /// Puntuación de la consulta; decide la selección por defecto.
    puntos: i32,
}

/// Datos de los que sale la lista.
pub(crate) struct Fuentes<'a> {
    pub(crate) tabs: &'a [Tab],
    pub(crate) grupos: &'a [TabGroup],
    pub(crate) activa: usize,
    pub(crate) storage: Option<&'a Storage>,
    pub(crate) buscador: &'a str,
    /// Hay otro navegador predeterminado al que mandar la página.
    pub(crate) externo: bool,
    /// Versión descargada que espera un reinicio.
    pub(crate) actualizacion: Option<&'a str>,
    pub(crate) idioma: Idioma,
    pub(crate) asistente: Ajuste,
}

/// Si los comandos del asistente se ofrecen: ninguno con «Ninguno», y el de
/// preguntar por la página, solo en una web que no sea privada.
fn ofrece(orden: &Orden, asistente: Ajuste, activa: Option<&Tab>) -> bool {
    match orden {
        Orden::AbrirAsistente | Orden::CambiarAsistente => asistente.activo(),
        Orden::PreguntarPagina => {
            asistente.activo() && activa.is_some_and(|t| admite_pagina(&t.url, t.private))
        }
        _ => true,
    }
}

/// Comandos fijos: (orden, etiqueta, atajo, solo en páginas web).
const COMANDOS: &[(Orden, Texto, &str, bool)] = &[
    (Orden::NuevaPestana, Texto::NuevaPestana, "Ctrl+T", false),
    (
        Orden::NuevaPrivada,
        Texto::NuevaPrivada,
        "Ctrl+Shift+N",
        false,
    ),
    (Orden::CerrarPestana, Texto::CerrarPestana, "Ctrl+W", false),
    (Orden::AlternarFijada, Texto::FijarPestana, "", false),
    (
        Orden::AlternarSilencio,
        Texto::SilenciarPestana,
        "Ctrl+M",
        false,
    ),
    (Orden::Recargar, Texto::Recargar, "Ctrl+R", false),
    (Orden::Atras, Texto::Atras, "Alt+←", false),
    (Orden::Adelante, Texto::Adelante, "Alt+→", false),
    (Orden::Historial, Texto::Historial, "Ctrl+H", false),
    (Orden::Descargas, Texto::Descargas, "Ctrl+J", false),
    (Orden::Marcadores, Texto::Marcadores, "Ctrl+Shift+B", false),
    (
        Orden::AlternarMarcador,
        Texto::AlternarMarcador,
        "Ctrl+D",
        true,
    ),
    (Orden::Ajustes, Texto::Ajustes, "Ctrl+,", false),
    (
        Orden::AlternarColumna,
        Texto::AlternarColumna,
        "Ctrl+Shift+L",
        false,
    ),
    (
        Orden::AbrirAsistente,
        Texto::AbrirAsistente,
        "Ctrl+Shift+E",
        false,
    ),
    (Orden::PreguntarPagina, Texto::PreguntarPagina, "", false),
    (Orden::CambiarAsistente, Texto::CambiarAsistente, "", false),
    (Orden::AlternarBloqueo, Texto::AlternarBloqueo, "", true),
    (
        Orden::NavegadorExterno,
        Texto::AbrirEnPredeterminado,
        "",
        true,
    ),
];

/// Ordena por puntuación descendente; a igualdad se respeta el orden de entrada.
fn por_puntuacion(mut filas: Vec<Fila>) -> impl Iterator<Item = Fila> {
    filas.sort_by_key(|fila| std::cmp::Reverse(fila.puntos));
    filas.into_iter()
}

/// Fila seleccionada mientras no se muevan flechas ni ratón: la de mayor
/// puntuación (a igualdad, la de más arriba), sin contar la de la dirección ni
/// la del asistente, que solo se eligen cuando no hay otra.
pub(crate) fn seleccion_inicial(filas: &[Fila]) -> usize {
    filas
        .iter()
        .enumerate()
        .filter(|(_, f)| !matches!(f.seccion, Seccion::Direccion | Seccion::Asistente))
        // `min_by_key` se queda con la primera de las empatadas.
        .min_by_key(|(_, f)| std::cmp::Reverse(f.puntos))
        .map_or(0, |(i, _)| i)
}

/// URL sin la barra final, para reconocer la misma página.
fn clave(url: &str) -> &str {
    url.strip_suffix('/').unwrap_or(url)
}

/// Mejor puntuación de la consulta, seguida, en cualquiera de los textos.
fn mejor(consulta: &str, textos: [&str; 2]) -> Option<i32> {
    textos
        .iter()
        .filter_map(|t| puntos_texto(consulta, t))
        .max()
}

/// Puntuación de una página guardada: por su título o su dirección (con el
/// esquema solo si se ha escrito).
fn puntos_pagina(consulta: &str, titulo: &str, url: &str) -> Option<i32> {
    let direccion = if consulta.contains("://") {
        url
    } else {
        sin_esquema(url)
    };
    mejor(consulta, [titulo, direccion])
}

fn sin_esquema(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, resto)| resto)
}

/// Fila de una página guardada (marcador o historial).
fn fila_pagina(seccion: Seccion, url: String, titulo: &str, puntos: i32) -> Fila {
    let (etiqueta, detalle) = if titulo.trim().is_empty() {
        (url.clone(), String::new())
    } else {
        (titulo.to_owned(), sin_esquema(&url).to_owned())
    };
    Fila {
        seccion,
        etiqueta,
        detalle,
        atajo: "",
        privada: false,
        orden: Orden::Abrir(url),
        puntos,
    }
}

/// Lista de resultados para `consulta`. Con la consulta vacía solo salen los
/// comandos y las pestañas abiertas.
pub(crate) fn construir_filas(consulta: &str, fuentes: &Fuentes) -> Vec<Fila> {
    let consulta = consulta.trim();
    let url_activa = fuentes
        .tabs
        .get(fuentes.activa)
        .map_or("", |t| t.url.as_str());
    let en_web = url_activa.starts_with("http");
    let activa = fuentes.tabs.get(fuentes.activa);

    let comandos = COMANDOS
        .iter()
        .filter(|(.., solo_web)| en_web || !solo_web)
        .filter(|(orden, ..)| ofrece(orden, fuentes.asistente, activa))
        .filter(|(orden, ..)| fuentes.externo || *orden != Orden::NavegadorExterno)
        .filter(|(orden, ..)| *orden != Orden::AlternarFijada || activa.is_none_or(Tab::fijable))
        .filter(|(orden, ..)| {
            *orden != Orden::AlternarSilencio || activa.is_none_or(Tab::puede_silenciar)
        })
        .filter_map(|(orden, etiqueta, atajo, _)| {
            // Los que alternan se llaman según lo que vayan a hacer.
            let texto = match orden {
                Orden::AlternarFijada if activa.is_some_and(|t| t.pinned) => Texto::DesfijarPestana,
                Orden::AlternarSilencio if activa.is_some_and(|t| t.muted) => Texto::QuitarSilencio,
                _ => *etiqueta,
            };
            let etiqueta = i18n::en_idioma(fuentes.idioma, texto);
            let puntos = puntos_comando(consulta, etiqueta)?;
            let detalle = match orden {
                Orden::AlternarBloqueo => adblock::host_of(url_activa).unwrap_or("").to_owned(),
                _ => String::new(),
            };
            Some(Fila {
                seccion: Seccion::Comandos,
                etiqueta: etiqueta.to_owned(),
                detalle,
                atajo,
                privada: false,
                orden: orden.clone(),
                puntos,
            })
        })
        .collect::<Vec<_>>();
    let mut comandos = comandos;
    if let Some(version) = fuentes.actualizacion {
        let etiqueta = i18n::reiniciar_para_actualizar(fuentes.idioma, version);
        if let Some(puntos) = puntos_comando(consulta, &etiqueta) {
            comandos.push(Fila {
                seccion: Seccion::Comandos,
                etiqueta,
                detalle: String::new(),
                atajo: "",
                privada: false,
                orden: Orden::Actualizar,
                puntos,
            });
        }
    }
    // Páginas ya listadas, para no repetirlas más abajo.
    let mut vistas: HashSet<String> = HashSet::new();

    // Las privadas no se enseñan, salvo la que ya se está viendo.
    let pestanas = fuentes
        .tabs
        .iter()
        .enumerate()
        .filter(|(i, t)| !t.private || *i == fuentes.activa)
        .filter_map(|(i, t)| {
            let interna = t.url == motor::NEWTAB_URL || t.url == motor::PRIVATE_NEWTAB_URL;
            let host = if interna {
                String::new()
            } else {
                short_host(&t.url)
            };
            let etiqueta = t.titulo_visible(fuentes.idioma).to_owned();
            let puntos = mejor(consulta, [&etiqueta, &host])?;
            vistas.insert(clave(&t.url).to_owned());
            // Delante del host, lo que la distingue: su grupo o que es privada.
            let marca = if t.private {
                Some(i18n::en_idioma(fuentes.idioma, Texto::EtiquetaPrivada))
            } else {
                t.group
                    .and_then(|g| fuentes.grupos.iter().find(|x| x.id == g))
                    .map(|g| g.name.as_str())
            };
            let detalle = match marca {
                Some(marca) if host.is_empty() => marca.to_owned(),
                Some(marca) => format!("{marca} · {host}"),
                None => host,
            };
            Some(Fila {
                seccion: Seccion::Pestanas,
                etiqueta,
                detalle,
                atajo: "",
                privada: t.private,
                orden: Orden::ActivarPestana(i),
                puntos,
            })
        })
        .collect();
    let mut filas: Vec<Fila> = por_puntuacion(pestanas).collect();
    filas.extend(por_puntuacion(comandos));

    if consulta.is_empty() {
        return filas;
    }

    if let Some(storage) = fuentes.storage {
        let marcadores = storage
            .list_bookmarks()
            .into_iter()
            .filter_map(|b| {
                let puntos = puntos_pagina(consulta, &b.title, &b.url)?;
                Some(fila_pagina(Seccion::Marcadores, b.url, &b.title, puntos))
            })
            .collect();
        filas.extend(
            por_puntuacion(marcadores)
                .filter(|f| es_nueva(&mut vistas, f))
                .take(MAX_GUARDADAS),
        );

        // Se piden de más para que las repetidas no dejen huecos (con y sin
        // barra final).
        let historial = storage
            .history_matching(consulta, MAX_GUARDADAS + 2 * vistas.len(), |url, titulo| {
                puntos_pagina(consulta, titulo, url).is_some()
            })
            .into_iter()
            .map(|(url, titulo)| {
                let puntos = puntos_pagina(consulta, &titulo, &url).unwrap_or(0);
                fila_pagina(Seccion::Historial, url, &titulo, puntos)
            })
            .filter(|f| es_nueva(&mut vistas, f))
            .take(MAX_GUARDADAS)
            .collect();
        filas.extend(por_puntuacion(historial));
    }

    if let Some(url) = url_from_input(consulta, fuentes.buscador) {
        let etiqueta = if es_busqueda(consulta, fuentes.buscador) {
            i18n::buscar(fuentes.idioma, consulta)
        } else {
            i18n::ir_a(fuentes.idioma, &url)
        };
        filas.push(Fila {
            seccion: Seccion::Direccion,
            etiqueta,
            detalle: String::new(),
            atajo: "",
            privada: false,
            orden: Orden::Abrir(url),
            puntos: 0,
        });
    }
    if fuentes.asistente.activo() {
        let nombre = fuentes.asistente.elegido().map(|a| a.nombre);
        filas.push(Fila {
            seccion: Seccion::Asistente,
            etiqueta: i18n::preguntar_a(fuentes.idioma, nombre, consulta),
            detalle: String::new(),
            atajo: "",
            privada: false,
            orden: Orden::Preguntar(consulta.to_owned()),
            puntos: 0,
        });
    }
    filas
}

/// Apunta la página de la fila; false si ya estaba en la lista.
fn es_nueva(vistas: &mut HashSet<String>, fila: &Fila) -> bool {
    match &fila.orden {
        Orden::Abrir(url) => vistas.insert(clave(url).to_owned()),
        _ => true,
    }
}

impl AscuaApp {
    pub(crate) fn toggle_palette(&mut self) {
        if self.paleta.abierta {
            self.paleta.abierta = false;
        } else {
            self.open_palette();
        }
    }

    /// Abre la paleta en blanco, cerrando cualquier otro panel o menú.
    pub(crate) fn open_palette(&mut self) {
        self.close_overlays();
        self.close_suggestions();
        self.tab_menu = None;
        self.group_menu = None;
        self.paleta = Paleta {
            abierta: true,
            desplazar: true,
            enfocar: true,
            ..Default::default()
        };
        // Si el foco estaba en la página, el teclado sigue en el WebView.
        self.foco_propio();
    }

    fn filas_paleta(&self) -> Vec<Fila> {
        let estado = self.actualizador.estado();
        construir_filas(
            &self.paleta.consulta,
            &Fuentes {
                tabs: &self.tabs.tabs,
                grupos: &self.tabs.groups,
                activa: self.tabs.active,
                storage: self.storage.as_ref(),
                buscador: self.settings.search_template(),
                externo: self.navegador_externo,
                actualizacion: estado.version_lista(),
                idioma: i18n::idioma(),
                asistente: self.asistente(),
            },
        )
    }

    /// Cierra la paleta y hace lo que pide la fila elegida.
    fn ejecutar_orden(&mut self, ctx: &egui::Context, orden: Orden, pending: &mut Vec<Action>) {
        self.close_overlays();
        match orden {
            Orden::NuevaPestana => pending.push(Action::NewTab),
            Orden::NuevaPrivada => pending.push(Action::NewPrivateTab),
            Orden::CerrarPestana => pending.push(Action::CloseTab(self.tabs.active)),
            Orden::AlternarFijada => pending.push(Action::TogglePin(self.tabs.active)),
            Orden::AlternarSilencio => pending.push(Action::ToggleMute(self.tabs.active)),
            Orden::Recargar => pending.push(Action::Reload),
            Orden::Atras => pending.push(Action::Back),
            Orden::Adelante => pending.push(Action::Forward),
            Orden::Historial => self.toggle_history(),
            Orden::Marcadores => self.toggle_bookmarks(),
            Orden::AlternarMarcador => pending.push(Action::ToggleBookmark),
            Orden::Ajustes => self.toggle_settings(),
            Orden::Descargas => self.toggle_downloads(),
            Orden::AlternarBloqueo => self.toggle_site_adblock(pending),
            Orden::AlternarColumna => self.alternar_columna(),
            Orden::NavegadorExterno => pending.push(Action::OpenInDefaultBrowser),
            Orden::Actualizar => self.reiniciar_para_actualizar(ctx),
            Orden::ActivarPestana(i) => pending.push(Action::ActivateTab(i)),
            Orden::Abrir(url) => pending.push(Action::NavigateTo(url)),
            Orden::AbrirAsistente => self.pedir_asistente(Intencion::Abrir, pending),
            Orden::CambiarAsistente => self.pedir_asistente(Intencion::Cambiar, pending),
            Orden::Preguntar(texto) => {
                self.pedir_asistente(Intencion::Preguntar(texto), pending);
            }
            Orden::PreguntarPagina => {
                let pregunta = self
                    .tabs
                    .active_tab()
                    .filter(|t| admite_pagina(&t.url, t.private))
                    .map(|t| pregunta_sobre(&t.url));
                if let Some(pregunta) = pregunta {
                    self.pedir_asistente(Intencion::Preguntar(pregunta), pending);
                }
            }
        }
    }

    /// La caja centrada sobre fondo carbón; Esc y el WebView oculto los pone
    /// `draw_overlay`.
    pub(crate) fn overlay_palette(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        pending: &mut Vec<Action>,
    ) {
        velo(ui.painter(), area);
        // Antes de dibujar el campo, para que no se quede él con las teclas.
        let (abajo, arriba, enter) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });

        let margen = if area.width() < 520.0 { 8.0 } else { 24.0 };
        let ancho = (area.width() - 2.0 * margen).clamp(0.0, ANCHO_PALETA);
        let sobre = ARRIBA.min(area.height() * 0.06);
        let hueco = Rect::from_min_size(
            pos2(area.center().x - ancho / 2.0, area.top() + sobre),
            vec2(ancho, (area.height() - sobre - 8.0).max(0.0)),
        );
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(hueco)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::Frame::new()
            .fill(PALETA_FONDO)
            .stroke(Stroke::new(1.0, PALETA_BORDE))
            .corner_radius(14)
            .inner_margin(egui::Margin::same(10))
            .shadow(egui::Shadow {
                offset: [0, 18],
                blur: 48,
                spread: 0,
                color: Color32::from_black_alpha(140),
            })
            .show(&mut hijo, |ui| {
                ui.set_width((ancho - 22.0).max(0.0));
                ui.spacing_mut().item_spacing.y = 0.0;
                self.contenido_paleta(ui, (abajo, arriba, enter), hueco.bottom(), pending);
            });
    }

    fn campo_paleta(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect(
            rect,
            9.0,
            SURFACE_FIELD,
            Stroke::new(1.0, BRASA),
            StrokeKind::Inside,
        );
        dibujo::glifo(
            ui.painter(),
            self.icons_loaded,
            pos2(rect.left() + 22.0, rect.center().y),
            ICON_SEARCH,
            14.0,
            AMBAR,
        );
        ui.painter().text(
            pos2(rect.right() - 14.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            "Esc",
            egui::FontId::monospace(11.0),
            TEXT_SOFT,
        );
        let caja = Rect::from_min_max(
            pos2(rect.left() + 42.0, rect.center().y - 11.0),
            pos2(rect.right() - 50.0, rect.center().y + 11.0),
        );
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(caja));
        hijo.add(
            egui::TextEdit::singleline(&mut self.paleta.consulta)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .desired_width(caja.width())
                .font(egui::FontId::proportional(16.0))
                // Tab no saca el foco del campo.
                .lock_focus(true)
                .hint_text(t(Texto::PistaPaleta)),
        )
    }

    fn contenido_paleta(
        &mut self,
        ui: &mut egui::Ui,
        (abajo, arriba, enter): (bool, bool, bool),
        fondo: f32,
        pending: &mut Vec<Action>,
    ) {
        let campo = self.campo_paleta(ui);
        // También tras pinchar en un hueco, que deja el foco sin dueño.
        if self.paleta.enfocar || ui.memory(|m| m.focused().is_none()) {
            self.paleta.enfocar = false;
            campo.request_focus();
        }
        if campo.changed() {
            self.paleta.seleccion = None;
            self.paleta.desplazar = true;
        }

        let filas = self.filas_paleta();
        let total = filas.len();
        if total == 0 {
            return;
        }
        let mut seleccion = self
            .paleta
            .seleccion
            .map_or_else(|| seleccion_inicial(&filas), |s| s.min(total - 1));
        if abajo {
            seleccion = (seleccion + 1) % total;
        }
        if arriba {
            seleccion = (seleccion + total - 1) % total;
        }
        let desplazar = std::mem::take(&mut self.paleta.desplazar) || abajo || arriba;
        let mut movida = abajo || arriba;
        let raton_movido = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let mut elegida = enter.then_some(seleccion);
        let consulta = self.paleta.consulta.trim().to_owned();
        let con_iconos = self.icons_loaded;
        let logo = self.logo_texture(ui.ctx());
        let tabs = &self.tabs.tabs;

        let alto = (fondo - ui.cursor().top() - 11.0).max(0.0);
        egui::ScrollArea::vertical()
            .max_height(alto)
            .min_scrolled_height(alto)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut anterior = None;
                for (i, fila) in filas.iter().enumerate() {
                    // El asistente va pegado a la fila de la dirección.
                    let nueva = anterior != Some(fila.seccion);
                    let rotulo = (nueva && fila.seccion != Seccion::Asistente).then(|| {
                        anterior = Some(fila.seccion);
                        dibujar_rotulo(ui, fila.seccion)
                    });
                    let pestana = match fila.orden {
                        Orden::ActivarPestana(n) => tabs.get(n),
                        _ => None,
                    };
                    let resp = dibujar_fila(ui, fila, i == seleccion, &consulta, con_iconos);
                    if let Some(tab) = pestana.filter(|_| !fila.privada) {
                        icono_de_pestana(ui, resp.rect, tab, logo.as_ref());
                    }
                    // Solo si el ratón se mueve: parado no pisa al teclado.
                    if raton_movido && resp.hovered() {
                        seleccion = i;
                        movida = true;
                    }
                    if resp.clicked() {
                        elegida = Some(i);
                    }
                    if desplazar && i == seleccion {
                        // La primera de una sección arrastra su rótulo.
                        let zona = rotulo.map_or(resp.rect, |r| r.union(resp.rect));
                        ui.scroll_to_rect(zona, None);
                    }
                }
            });
        if movida {
            self.paleta.seleccion = Some(seleccion);
        }

        if let Some(fila) = elegida.and_then(|i| filas.get(i)) {
            self.ejecutar_orden(ui.ctx(), fila.orden.clone(), pending);
            ui.ctx().request_repaint();
        }
    }
}

/// Carbón con un resplandor de brasa arriba.
fn velo(pintor: &egui::Painter, area: Rect) {
    let esquina = egui::CornerRadius {
        nw: 10,
        ..Default::default()
    };
    pintor.rect_filled(area, esquina, VELO_BORDE);
    const PASOS: u32 = 32;
    let centro = pos2(area.center().x, area.top());
    let (rx, ry) = (area.width() * 0.45, area.height() * 0.8);
    let mut malla = egui::Mesh::default();
    malla.colored_vertex(centro, VELO_CENTRO);
    for i in 0..=PASOS {
        let a = std::f32::consts::PI * i as f32 / PASOS as f32;
        malla.colored_vertex(centro + vec2(a.cos() * rx, a.sin() * ry), VELO_BORDE);
    }
    for i in 1..=PASOS {
        malla.add_triangle(0, i, i + 1);
    }
    pintor.add(egui::Shape::mesh(malla));
}

/// Nombre atenuado de la sección, o la raya que separa la fila de la dirección.
fn dibujar_rotulo(ui: &mut egui::Ui, seccion: Seccion) -> Rect {
    let titulo = seccion.titulo();
    let alto = if titulo.is_some() { ALTO_SECCION } else { 15.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
    match titulo {
        Some(titulo) => {
            ui.painter().text(
                rect.left_bottom() + vec2(12.0, -3.0),
                egui::Align2::LEFT_BOTTOM,
                t(titulo),
                egui::FontId::proportional(11.5),
                TEXT_SOFT,
            );
        }
        None => {
            ui.painter().hline(
                rect.x_range(),
                rect.center().y,
                Stroke::new(1.0, PALETA_BORDE),
            );
        }
    }
    rect
}

/// El favicon de la pestaña o la inicial de su sitio, como en la columna.
fn icono_de_pestana(ui: &egui::Ui, fila: Rect, tab: &Tab, logo: Option<&egui::TextureHandle>) {
    let interna = tab.url == motor::NEWTAB_URL || tab.url == motor::PRIVATE_NEWTAB_URL;
    let host = if interna {
        String::new()
    } else {
        short_host(&tab.url)
    };
    let imagen = tab.favicon.as_ref().or(logo.filter(|_| interna));
    pintar_sitio(
        ui.painter(),
        pos2(fila.left() + 19.0, fila.center().y),
        imagen,
        &host,
        tab.titulo_visible(i18n::idioma()),
        false,
    );
}

/// Las privadas y el comando que abre una llevan el antifaz, como en el menú.
fn lleva_antifaz(fila: &Fila) -> bool {
    fila.privada || fila.orden == Orden::NuevaPrivada
}

fn icono_de(fila: &Fila) -> char {
    match (&fila.orden, fila.seccion) {
        // Encima va el icono del sitio: ver `icono_de_pestana`.
        (_, Seccion::Pestanas) => ' ',
        (_, Seccion::Historial) => ICON_HISTORY,
        (_, Seccion::Marcadores) => ICON_STAR,
        (_, Seccion::Direccion) => ICON_ENTER,
        (
            Orden::AbrirAsistente
            | Orden::PreguntarPagina
            | Orden::CambiarAsistente
            | Orden::Preguntar(_),
            _,
        ) => ICON_ASSISTANT,
        (Orden::NuevaPestana, _) => ICON_ADD,
        (Orden::NuevaPrivada, _) => ICON_ADD,
        (Orden::CerrarPestana, _) => ICON_CLOSE,
        (Orden::AlternarFijada, _) => ICON_PIN,
        // Encima va el altavoz dibujado.
        (Orden::AlternarSilencio, _) => ' ',
        (Orden::Recargar | Orden::Actualizar, _) => ICON_REFRESH,
        (Orden::Atras, _) => ICON_BACK,
        (Orden::Adelante, _) => ICON_FORWARD,
        (Orden::Historial, _) => ICON_HISTORY,
        (Orden::Descargas, _) => ICON_DOWNLOAD,
        (Orden::Marcadores | Orden::AlternarMarcador, _) => ICON_STAR,
        (Orden::Ajustes, _) => ICON_SETTINGS,
        (Orden::AlternarColumna, _) => ICON_COLUMN,
        (Orden::AlternarBloqueo, _) => ICON_SHIELD,
        (Orden::NavegadorExterno, _) => ICON_OPEN_OUT,
        (Orden::ActivarPestana(_) | Orden::Abrir(_), _) => ICON_COMMANDS,
    }
}

fn dibujar_fila(
    ui: &mut egui::Ui,
    fila: &Fila,
    seleccionada: bool,
    consulta: &str,
    con_iconos: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ALTO_FILA), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            seleccionada,
            fila.etiqueta.clone(),
        )
    });
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let pintor = ui.painter().clone();
    let mut color_icono = TEXT_SOFT;
    if seleccionada {
        dibujo::degradado(
            &pintor,
            rect,
            egui::CornerRadius::same(8),
            mezcla(PALETA_FONDO, BRASA, 0.26),
            mezcla(PALETA_FONDO, BRASA, 0.06),
            false,
        );
        color_icono = AMBAR;
    }
    let y = rect.center().y;
    let color = if fila.privada { TEXT_PRIVATE } else { INK };
    if lleva_antifaz(fila) {
        dibujo::antifaz(&pintor, pos2(rect.left() + 19.0, y), TEXT_PRIVATE);
    } else if fila.orden == Orden::AlternarSilencio {
        // Tachado en «Silenciar»; con sus ondas en «Quitar silencio».
        let tachado = fila.etiqueta == t(Texto::SilenciarPestana);
        let centro = pos2(rect.left() + 19.0, y);
        dibujo::altavoz(&pintor, centro, tachado, color_icono, 0.9);
    } else if fila.seccion != Seccion::Pestanas {
        dibujo::glifo(
            &pintor,
            con_iconos,
            pos2(rect.left() + 19.0, y),
            icono_de(fila),
            12.0,
            color_icono,
        );
    }

    // A la derecha, el atajo o lo que hará Enter.
    let derecha = match fila.seccion {
        Seccion::Pestanas if seleccionada => t(Texto::IrALaPestana),
        Seccion::Direccion => "Enter",
        _ => fila.atajo,
    };
    let derecha =
        pintor.layout_no_wrap(derecha.to_owned(), egui::FontId::monospace(11.0), TEXT_SOFT);
    let ancho_derecha = derecha.size().x;
    pintor.galley(
        pos2(
            rect.right() - 12.0 - ancho_derecha,
            y - derecha.size().y / 2.0,
        ),
        derecha,
        TEXT_SOFT,
    );

    let mut texto = egui::text::LayoutJob::default();
    // Centrados entre sí: con dos tamaños, alinear por abajo descuadra.
    let formato = |tamano, color, familia: egui::FontFamily| egui::TextFormat {
        valign: egui::Align::Center,
        ..egui::TextFormat::simple(egui::FontId::new(tamano, familia), color)
    };
    let normal = || egui::FontFamily::Proportional;
    // Los títulos pueden traer saltos de línea; aquí va todo en una.
    let etiqueta = fila.etiqueta.replace(['\n', '\r'], " ");
    // Fuera de los comandos la coincidencia es seguida: si está en la
    // dirección, no se resaltan letras sueltas del título.
    let resaltable = match fila.seccion {
        Seccion::Direccion | Seccion::Asistente => false,
        Seccion::Comandos => true,
        _ => contiene(consulta, &etiqueta),
    };
    let tramos = if !resaltable {
        Vec::new()
    } else {
        resaltado(consulta, &etiqueta)
    };
    let mut hecho = 0;
    for tramo in tramos {
        texto.append(
            &etiqueta[hecho..tramo.start],
            0.0,
            formato(14.0, color, normal()),
        );
        texto.append(
            &etiqueta[tramo.clone()],
            0.0,
            formato(14.0, AMBAR, peso_negrita()),
        );
        hecho = tramo.end;
    }
    texto.append(&etiqueta[hecho..], 0.0, formato(14.0, color, normal()));
    texto.append(&fila.detalle, 10.0, formato(12.0, TEXT_SOFT, normal()));
    texto.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - ancho_derecha - 60.0);
    let galera = pintor.layout_job(texto);
    dibujo::a_la_izquierda(&pintor, rect.left() + 38.0, y, galera, INK);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::DUCKDUCKGO_TEMPLATE;

    fn pestana(url: &str, titulo: &str, privada: bool) -> Tab {
        let mut tab = Tab::restored(url, titulo);
        tab.private = privada;
        tab
    }

    fn pestanas() -> Vec<Tab> {
        vec![
            pestana("https://example.com/", "Example Domain", false),
            pestana("https://www.rust-lang.org/", "Rust", false),
        ]
    }

    fn filas(consulta: &str, tabs: &[Tab], storage: Option<&Storage>) -> Vec<Fila> {
        construir_filas(
            consulta,
            &Fuentes {
                tabs,
                grupos: &[],
                activa: 0,
                storage,
                buscador: DUCKDUCKGO_TEMPLATE,
                externo: true,
                actualizacion: None,
                idioma: Idioma::Es,
                asistente: Ajuste::Ninguno,
            },
        )
    }

    fn almacen(paginas: usize) -> Storage {
        let storage = Storage::in_memory().unwrap();
        for i in 0..paginas {
            let visitada = format!("https://visitada{i}.es/");
            storage.record_visit(&visitada, "Página guardada").unwrap();
            let marcada = format!("https://marcada{i}.es/");
            storage
                .add_bookmark(&marcada, "Página guardada", None)
                .unwrap();
        }
        storage
    }

    #[test]
    fn consulta_vacia_solo_comandos_y_pestanas() {
        let storage = almacen(3);
        let lista = filas("", &pestanas(), Some(&storage));
        assert!(
            lista
                .iter()
                .all(|f| matches!(f.seccion, Seccion::Comandos | Seccion::Pestanas))
        );
        // Las dos pestañas y después todos los comandos, en su orden, menos los
        // tres del asistente, que aquí está en «Ninguno».
        assert_eq!(lista.len(), COMANDOS.len() + 2 - 3);
        assert_eq!(lista[0].orden, Orden::ActivarPestana(0));
        assert_eq!(lista[1].orden, Orden::ActivarPestana(1));
        assert_eq!(lista[2].orden, Orden::NuevaPestana);
    }

    #[test]
    fn ajus_pone_ajustes_primero() {
        let lista = filas("ajus", &pestanas(), None);
        assert_eq!(lista[0].seccion, Seccion::Comandos);
        assert_eq!(lista[0].orden, Orden::Ajustes);
        assert_eq!(lista[0].atajo, "Ctrl+,");
    }

    #[test]
    fn direccion_va_a_y_texto_libre_busca() {
        let ultima = filas("localhost:3000", &pestanas(), None).pop().unwrap();
        assert_eq!(ultima.seccion, Seccion::Direccion);
        assert_eq!(ultima.etiqueta, "Ir a http://localhost:3000");
        assert_eq!(
            ultima.orden,
            Orden::Abrir("http://localhost:3000".to_owned())
        );

        let ultima = filas("  gatos negros ", &pestanas(), None).pop().unwrap();
        assert_eq!(ultima.etiqueta, "Buscar «gatos negros»");
        assert_eq!(
            ultima.orden,
            Orden::Abrir("https://duckduckgo.com/?q=gatos+negros".to_owned())
        );
    }

    #[test]
    fn incognito_solo_aparece_si_es_la_activa() {
        let tabs = vec![
            pestana("https://a.es/", "Secreta activa", true),
            pestana("https://b.es/", "Secreta oculta", true),
            pestana("https://c.es/", "Secreta no es", false),
        ];
        for consulta in ["", "secreta"] {
            let ordenes: Vec<Orden> = filas(consulta, &tabs, None)
                .into_iter()
                .filter(|f| f.seccion == Seccion::Pestanas)
                .map(|f| f.orden)
                .collect();
            assert_eq!(
                ordenes,
                [Orden::ActivarPestana(0), Orden::ActivarPestana(2)]
            );
        }
    }

    #[test]
    fn la_orden_de_fijar_dice_lo_que_hara_y_no_sale_en_privadas() {
        let mut tabs = pestanas();
        let etiqueta = |tabs: &[Tab]| {
            filas("", tabs, None)
                .into_iter()
                .find(|f| f.orden == Orden::AlternarFijada)
                .map(|f| f.etiqueta)
        };
        assert_eq!(etiqueta(&tabs).as_deref(), Some("Fijar pestaña"));
        tabs[0].pinned = true;
        assert_eq!(etiqueta(&tabs).as_deref(), Some("Desfijar pestaña"));
        tabs[0].pinned = false;
        tabs[0].private = true;
        assert_eq!(etiqueta(&tabs), None);
    }

    #[test]
    fn la_orden_de_silenciar_dice_lo_que_hara() {
        let mut tabs = pestanas();
        let fila = |tabs: &[Tab]| {
            filas("", tabs, None)
                .into_iter()
                .find(|f| f.orden == Orden::AlternarSilencio)
                .map(|f| (f.etiqueta, f.atajo))
        };
        let silenciar = ("Silenciar pestaña".to_owned(), "Ctrl+M");
        assert_eq!(fila(&tabs), Some(silenciar));
        tabs[0].muted = true;
        assert_eq!(fila(&tabs).map(|f| f.0).as_deref(), Some("Quitar silencio"));
    }

    #[test]
    fn marcadores_e_historial_se_limitan_a_cinco() {
        let storage = almacen(8);
        let lista = filas("guardada", &pestanas(), Some(&storage));
        for seccion in [Seccion::Marcadores, Seccion::Historial] {
            assert_eq!(lista.iter().filter(|f| f.seccion == seccion).count(), 5);
        }
    }

    /// Etiqueta de la fila seleccionada por defecto.
    fn elegida(lista: &[Fila]) -> &str {
        &lista[seleccion_inicial(lista)].etiqueta
    }

    #[test]
    fn rust_selecciona_la_pestana_y_no_un_comando() {
        let lista = filas("rust", &pestanas(), None);
        assert!(lista.iter().all(|f| f.seccion != Seccion::Comandos));
        assert_eq!(
            lista[seleccion_inicial(&lista)].orden,
            Orden::ActivarPestana(1)
        );
    }

    #[test]
    fn seleccion_por_defecto_es_la_mejor_puntuada() {
        // "do" empieza palabra en la pestaña y en ningún comando.
        let tabs = vec![
            pestana("https://a.es/", "Modo oscuro", false),
            pestana("https://b.es/", "Documentos", false),
        ];
        assert_eq!(elegida(&filas("do", &tabs, None)), "Documentos");
        // A igualdad gana la de más arriba: la pestaña.
        let tabs = vec![pestana("https://a.es/", "Ajustes", false)];
        let lista = filas("ajus", &tabs, None);
        assert_eq!(
            lista[seleccion_inicial(&lista)].orden,
            Orden::ActivarPestana(0)
        );
        // Una coincidencia de más abajo gana a una peor de más arriba.
        let tabs = vec![pestana("https://a.es/", "Canarios", false)];
        let storage = Storage::in_memory().unwrap();
        storage.add_bookmark("https://b.es/", "Rio", None).unwrap();
        let lista = filas("rio", &tabs, Some(&storage));
        assert_eq!(elegida(&lista), "Rio");
    }

    #[test]
    fn sin_coincidencias_se_selecciona_la_direccion() {
        let lista = filas("zzzz", &pestanas(), None);
        assert_eq!(elegida(&lista), "Buscar «zzzz»");
        let lista = filas("localhost:3000", &pestanas(), None);
        assert_eq!(elegida(&lista), "Ir a http://localhost:3000");
        // Con el campo vacío, la primera.
        assert_eq!(seleccion_inicial(&filas("", &pestanas(), None)), 0);
    }

    #[test]
    fn marcadores_historial_y_pestanas_exigen_la_palabra_seguida() {
        let storage = Storage::in_memory().unwrap();
        storage
            .add_bookmark("https://noticias.es/", "Noticias de software libre", None)
            .unwrap();
        storage
            .record_visit("https://otra.es/", "Noticias de software libre")
            .unwrap();
        storage
            .record_visit("https://motores.es/", "Motores WEB en Rust")
            .unwrap();
        storage
            .add_bookmark("https://guia.es/", "Guía de estilo", None)
            .unwrap();
        let tabs = vec![pestana(
            "https://a.es/",
            "Noticias de software libre",
            false,
        )];
        let paginas = |consulta: &str| -> Vec<Orden> {
            filas(consulta, &tabs, Some(&storage))
                .into_iter()
                .filter(|f| !matches!(f.seccion, Seccion::Comandos | Seccion::Direccion))
                .map(|f| f.orden)
                .collect()
        };
        // Las letras de «web» salen sueltas en «software libre»: no cuenta.
        assert_eq!(
            paginas("web"),
            [Orden::Abrir("https://motores.es/".to_owned())]
        );
        // Sin tildes ni mayúsculas, por título o por dirección.
        for consulta in ["guia", "GUÍA.es"] {
            assert_eq!(
                paginas(consulta),
                [Orden::Abrir("https://guia.es/".to_owned())],
                "{consulta}"
            );
        }
        assert_eq!(paginas("motores.es").len(), 1);
        assert_eq!(paginas("https://motores").len(), 1);
    }

    #[test]
    fn una_pagina_no_se_repite_entre_secciones() {
        let storage = Storage::in_memory().unwrap();
        // Abierta en una pestaña (guardada sin la barra final).
        storage
            .add_bookmark("https://example.com", "Guardada abierta", None)
            .unwrap();
        storage
            .record_visit("https://example.com/", "Guardada abierta")
            .unwrap();
        // Marcada y visitada.
        storage
            .add_bookmark("https://marcada.es/", "Guardada marcada", None)
            .unwrap();
        storage
            .record_visit("https://marcada.es", "Guardada marcada")
            .unwrap();
        // Solo visitada; la ruta distinta es otra página.
        storage
            .record_visit("https://marcada.es/otra", "Guardada visitada")
            .unwrap();
        let tabs = vec![pestana("https://example.com/", "Guardada abierta", false)];
        let lista = filas("guardada", &tabs, Some(&storage));
        let abiertas = |seccion| -> Vec<Orden> {
            lista
                .iter()
                .filter(|f| f.seccion == seccion)
                .map(|f| f.orden.clone())
                .collect()
        };
        assert_eq!(abiertas(Seccion::Pestanas), [Orden::ActivarPestana(0)]);
        assert_eq!(
            abiertas(Seccion::Marcadores),
            [Orden::Abrir("https://marcada.es/".to_owned())]
        );
        assert_eq!(
            abiertas(Seccion::Historial),
            [Orden::Abrir("https://marcada.es/otra".to_owned())]
        );
    }

    #[test]
    fn sin_otro_navegador_no_se_ofrece_abrir_fuera() {
        let tabs = pestanas();
        let lista = construir_filas(
            "",
            &Fuentes {
                tabs: &tabs,
                grupos: &[],
                activa: 0,
                storage: None,
                buscador: DUCKDUCKGO_TEMPLATE,
                externo: false,
                actualizacion: None,
                idioma: Idioma::Es,
                asistente: Ajuste::Ninguno,
            },
        );
        assert!(lista.iter().all(|f| f.orden != Orden::NavegadorExterno));
    }

    #[test]
    fn con_una_version_descargada_se_ofrece_reiniciar() {
        let tabs = pestanas();
        let lista = |actualizacion, consulta: &str| {
            construir_filas(
                consulta,
                &Fuentes {
                    tabs: &tabs,
                    grupos: &[],
                    activa: 0,
                    storage: None,
                    buscador: DUCKDUCKGO_TEMPLATE,
                    externo: false,
                    actualizacion,
                    idioma: Idioma::Es,
                    asistente: Ajuste::Ninguno,
                },
            )
        };
        let hay = |filas: &[Fila]| filas.iter().any(|f| f.orden == Orden::Actualizar);
        assert!(!hay(&lista(None, "")));
        assert!(hay(&lista(Some("0.2.0"), "")));
        assert_eq!(
            elegida(&lista(Some("0.2.0"), "actualizar")),
            "Reiniciar para actualizar a 0.2.0"
        );
    }

    #[test]
    fn la_paleta_en_ingles() {
        let tabs = pestanas();
        let lista = |consulta: &str| {
            construir_filas(
                consulta,
                &Fuentes {
                    tabs: &tabs,
                    grupos: &[],
                    activa: 0,
                    storage: None,
                    buscador: DUCKDUCKGO_TEMPLATE,
                    externo: false,
                    actualizacion: None,
                    idioma: Idioma::En,
                    asistente: Ajuste::Ninguno,
                },
            )
        };
        assert_eq!(lista("")[2].etiqueta, "New tab");
        assert_eq!(lista("sett")[0].orden, Orden::Ajustes);
        assert_eq!(elegida(&lista("zzzz")), "Search “zzzz”");
        assert_eq!(
            elegida(&lista("localhost:3000")),
            "Go to http://localhost:3000"
        );
    }

    fn con_asistente(consulta: &str, tabs: &[Tab], asistente: Ajuste) -> Vec<Fila> {
        construir_filas(
            consulta,
            &Fuentes {
                tabs,
                grupos: &[],
                activa: 0,
                storage: None,
                buscador: DUCKDUCKGO_TEMPLATE,
                externo: false,
                actualizacion: None,
                idioma: Idioma::Es,
                asistente,
            },
        )
    }

    #[test]
    fn los_comandos_del_asistente_siguen_al_ajuste_y_a_la_pagina() {
        let claude = Ajuste::Elegido(&crate::asistente::ASISTENTES[1]);
        let suyas = |tabs: &[Tab], ajuste| -> Vec<Orden> {
            con_asistente("", tabs, ajuste)
                .into_iter()
                .map(|f| f.orden)
                .filter(|o| {
                    matches!(
                        o,
                        Orden::AbrirAsistente | Orden::PreguntarPagina | Orden::CambiarAsistente
                    )
                })
                .collect()
        };
        let todas = [
            Orden::AbrirAsistente,
            Orden::PreguntarPagina,
            Orden::CambiarAsistente,
        ];
        let sin_pagina = [Orden::AbrirAsistente, Orden::CambiarAsistente];
        for ajuste in [Ajuste::SinElegir, claude] {
            assert_eq!(suyas(&pestanas(), ajuste), todas);
            for (url, privada) in [
                ("https://a.es/", true),
                (motor::NEWTAB_URL, false),
                ("file:///C:/a.html", false),
            ] {
                let tabs = vec![pestana(url, "", privada)];
                assert_eq!(suyas(&tabs, ajuste), sin_pagina, "{url}");
            }
        }
        assert!(suyas(&pestanas(), Ajuste::Ninguno).is_empty());
    }

    #[test]
    fn preguntar_va_lo_ultimo_y_no_se_preselecciona() {
        let claude = Ajuste::Elegido(&crate::asistente::ASISTENTES[1]);
        let lista = con_asistente("zzzz", &pestanas(), claude);
        let ultima = lista.last().unwrap();
        assert_eq!(ultima.etiqueta, "Preguntar a Claude: zzzz");
        assert_eq!(ultima.orden, Orden::Preguntar("zzzz".to_owned()));
        assert_eq!(elegida(&lista), "Buscar «zzzz»");
        assert_eq!(
            con_asistente("zzzz", &pestanas(), Ajuste::SinElegir)
                .last()
                .unwrap()
                .etiqueta,
            "Preguntar a un asistente: zzzz"
        );
        for (consulta, ajuste) in [("zzzz", Ajuste::Ninguno), ("  ", claude)] {
            let lista = con_asistente(consulta, &pestanas(), ajuste);
            assert!(lista.iter().all(|f| f.seccion != Seccion::Asistente));
        }
    }

    #[test]
    fn comandos_de_pagina_solo_en_paginas_web() {
        let tabs = vec![pestana(motor::NEWTAB_URL, "", false)];
        let lista = filas("", &tabs, None);
        for orden in [
            Orden::AlternarMarcador,
            Orden::AlternarBloqueo,
            Orden::NavegadorExterno,
        ] {
            assert!(lista.iter().all(|f| f.orden != orden), "{orden:?}");
        }
        assert_eq!(lista[0].etiqueta, "Nueva pestaña");
        assert_eq!(lista[0].seccion, Seccion::Pestanas);
    }

    #[test]
    fn la_pestana_dice_su_grupo_o_que_es_privada() {
        let grupo = TabGroup {
            id: 7,
            name: "Trabajo".to_owned(),
            color: [0; 3],
            collapsed: false,
        };
        let mut agrupada = pestana("https://a.es/", "Tablero", false);
        agrupada.group = Some(7);
        let tabs = vec![agrupada, pestana("https://b.es/", "Precios", true)];
        let lista = construir_filas(
            "",
            &Fuentes {
                tabs: &tabs,
                grupos: &[grupo],
                activa: 1,
                storage: None,
                buscador: DUCKDUCKGO_TEMPLATE,
                externo: false,
                actualizacion: None,
                idioma: Idioma::Es,
                asistente: Ajuste::Ninguno,
            },
        );
        assert_eq!(lista[0].detalle, "Trabajo · a.es");
        assert_eq!(lista[1].detalle, "privada · b.es");
    }
}
