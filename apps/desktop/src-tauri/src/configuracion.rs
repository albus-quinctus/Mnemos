//! Configuración de la aplicación: la última biblioteca abierta (spec 002),
//! el tema de la interfaz (spec 013) y el pase de diapositivas (spec 028).
//!
//! Se guarda en la carpeta de configuración del sistema (o en el disco, en
//! modo portátil) y no en la biblioteca: son preferencias de la aplicación, y
//! la ruta es absoluta y cambia de un equipo a otro.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

const ARCHIVO: &str = "configuracion.json";

/// Tema de la interfaz elegido en Ajustes (spec 013).
#[derive(Debug, Default, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tema {
    /// Sigue la preferencia del sistema operativo.
    #[default]
    Sistema,
    Claro,
    Oscuro,
}

/// Un valor desconocido (de una versión futura, o escrito a mano) se lee como
/// `Sistema` en vez de invalidar toda la configuración.
impl<'de> Deserialize<'de> for Tema {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "claro" => Tema::Claro,
            "oscuro" => Tema::Oscuro,
            _ => Tema::Sistema,
        })
    }
}

impl Tema {
    /// Tema nativo de la ventana (barra de título, menús del sistema).
    /// `None` deja que mande el sistema.
    pub fn nativo(self) -> Option<tauri::Theme> {
        match self {
            Tema::Sistema => None,
            Tema::Claro => Some(tauri::Theme::Light),
            Tema::Oscuro => Some(tauri::Theme::Dark),
        }
    }

    /// Color de fondo de la ventana antes del primer pintado: el `--fondo` de
    /// `tokens.css` que tendrá la página. `sistema_oscuro` solo cuenta con
    /// `Sistema`.
    pub fn color_fondo(self, sistema_oscuro: bool) -> tauri::window::Color {
        let oscuro = match self {
            Tema::Sistema => sistema_oscuro,
            Tema::Claro => false,
            Tema::Oscuro => true,
        };
        if oscuro { FONDO_OSCURO } else { FONDO_CLARO }
    }

    /// Guion que se ejecuta antes de cargar la página: pone `data-tema` en
    /// `<html>` para que no haya destello del tema contrario al arrancar. Si
    /// `<html>` aún no existe, espera a que aparezca.
    pub fn guion_inicial(self) -> Option<String> {
        let valor = match self {
            Tema::Sistema => return None,
            Tema::Claro => "claro",
            Tema::Oscuro => "oscuro",
        };
        Some(format!(
            "(function (t) {{\n\
             var poner = function () {{ document.documentElement.dataset.tema = t; }};\n\
             if (document.documentElement) {{ poner(); return; }}\n\
             new MutationObserver(function (_, o) {{\n\
             if (document.documentElement) {{ poner(); o.disconnect(); }}\n\
             }}).observe(document, {{ childList: true }});\n\
             }})(\"{valor}\");"
        ))
    }
}

/// `--fondo` claro y oscuro de la interfaz. Una prueba comprueba que coinciden
/// con `tokens.css` y `static/fondo-inicial.css`.
const FONDO_CLARO: tauri::window::Color = tauri::window::Color(0xf7, 0xf7, 0xf8, 0xff);
const FONDO_OSCURO: tauri::window::Color = tauri::window::Color(0x12, 0x13, 0x15, 0xff);

/// Segundos que se ve cada foto en el pase de diapositivas.
pub const SEGUNDOS_PASE: [u8; 3] = [3, 5, 10];

/// Segundos por foto si no se ha elegido nada o el valor no es válido.
const SEGUNDOS_POR_DEFECTO: u8 = 5;

/// Velocidad y orden del pase de diapositivas (spec 028).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Diapositivas {
    /// 3, 5 o 10. Cualquier otro valor (de una versión futura, o escrito a
    /// mano) se lee como 5.
    #[serde(default = "segundos_por_defecto", deserialize_with = "leer_segundos")]
    pub segundos: u8,
    #[serde(default)]
    pub aleatorio: bool,
}

impl Default for Diapositivas {
    fn default() -> Self {
        Self {
            segundos: SEGUNDOS_POR_DEFECTO,
            aleatorio: false,
        }
    }
}

impl Diapositivas {
    /// Ajustes con `segundos` corregido si no es uno de [`SEGUNDOS_PASE`].
    pub fn nuevos(segundos: u8, aleatorio: bool) -> Self {
        let segundos = if SEGUNDOS_PASE.contains(&segundos) {
            segundos
        } else {
            SEGUNDOS_POR_DEFECTO
        };
        Self {
            segundos,
            aleatorio,
        }
    }
}

fn segundos_por_defecto() -> u8 {
    SEGUNDOS_POR_DEFECTO
}

/// Lee los segundos sin fallar: un número que no está en [`SEGUNDOS_PASE`], o
/// algo que no es un número, se lee como 5 sin perder el resto.
fn leer_segundos<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let valor = serde_json::Value::deserialize(d)?;
    let segundos = valor
        .as_u64()
        .and_then(|n| u8::try_from(n).ok())
        .unwrap_or(0);
    Ok(Diapositivas::nuevos(segundos, false).segundos)
}

/// Un valor que no es un objeto se lee con los valores por defecto en vez de
/// invalidar toda la configuración.
fn leer_diapositivas<'de, D: Deserializer<'de>>(d: D) -> Result<Diapositivas, D::Error> {
    let valor = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(valor).unwrap_or_default())
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Configuracion {
    pub ultima_biblioteca: Option<PathBuf>,
    #[serde(default)]
    pub tema: Tema,
    #[serde(default, deserialize_with = "leer_diapositivas")]
    pub diapositivas: Diapositivas,
}

impl Configuracion {
    /// Lee la configuración de `carpeta`. Si falta o está dañada, devuelve la
    /// configuración vacía: nunca impide abrir la aplicación.
    pub fn leer(carpeta: &Path) -> Self {
        fs::read_to_string(carpeta.join(ARCHIVO))
            .ok()
            .and_then(|texto| serde_json::from_str(&texto).ok())
            .unwrap_or_default()
    }

    /// Guarda la configuración en `carpeta`, creándola si hace falta. Primero
    /// se escribe a un archivo temporal, así que un corte no deja el archivo a medias.
    pub fn guardar(&self, carpeta: &Path) -> io::Result<()> {
        fs::create_dir_all(carpeta)?;
        let texto = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let temporal = carpeta.join(format!("{ARCHIVO}.tmp"));
        fs::write(&temporal, texto)?;
        fs::rename(temporal, carpeta.join(ARCHIVO))
    }

    /// Lee la configuración de `carpeta`, aplica `cambio` y la guarda: cambiar
    /// un campo (la última biblioteca, el tema) no borra los demás.
    pub fn cambiar(carpeta: &Path, cambio: impl FnOnce(&mut Self)) -> io::Result<()> {
        let mut config = Self::leer(carpeta);
        cambio(&mut config);
        config.guardar(carpeta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_fondo_sigue_al_tema_elegido_y_con_sistema_a_la_preferencia() {
        for sistema_oscuro in [false, true] {
            assert_eq!(Tema::Claro.color_fondo(sistema_oscuro), FONDO_CLARO);
            assert_eq!(Tema::Oscuro.color_fondo(sistema_oscuro), FONDO_OSCURO);
        }
        assert_eq!(Tema::Sistema.color_fondo(false), FONDO_CLARO);
        assert_eq!(Tema::Sistema.color_fondo(true), FONDO_OSCURO);
    }

    #[test]
    fn el_fondo_inicial_coincide_con_el_de_la_interfaz() {
        let css = [
            include_str!("../../src/lib/estilos/tokens.css"),
            include_str!("../../static/fondo-inicial.css"),
        ];
        for color in [FONDO_CLARO, FONDO_OSCURO] {
            let tauri::window::Color(r, g, b, _) = color;
            let hex = format!("#{r:02x}{g:02x}{b:02x}");
            assert!(css.iter().all(|c| c.contains(&hex)), "falta {hex}");
        }
    }

    #[test]
    fn sin_archivo_la_configuracion_esta_vacia() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Configuracion::leer(dir.path()), Configuracion::default());
    }

    #[test]
    fn recuerda_la_ultima_biblioteca() {
        let dir = tempfile::tempdir().unwrap();
        let config = Configuracion {
            ultima_biblioteca: Some(PathBuf::from("/media/disco/Biblioteca")),
            ..Default::default()
        };
        config.guardar(&dir.path().join("mnemos")).unwrap();
        assert_eq!(Configuracion::leer(&dir.path().join("mnemos")), config);
        assert!(
            !dir.path()
                .join("mnemos")
                .join("configuracion.json.tmp")
                .exists()
        );
    }

    #[test]
    fn un_archivo_danado_no_impide_arrancar() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(ARCHIVO), "{ no es json").unwrap();
        assert_eq!(Configuracion::leer(dir.path()), Configuracion::default());
    }

    #[test]
    fn una_configuracion_antigua_sin_tema_sigue_al_sistema() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(ARCHIVO),
            r#"{ "ultima_biblioteca": "/media/disco/Biblioteca" }"#,
        )
        .unwrap();
        let config = Configuracion::leer(dir.path());
        assert_eq!(config.tema, Tema::Sistema);
        assert_eq!(
            config.ultima_biblioteca,
            Some(PathBuf::from("/media/disco/Biblioteca"))
        );
    }

    #[test]
    fn un_tema_desconocido_sigue_al_sistema_sin_perder_lo_demas() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(ARCHIVO),
            r#"{ "ultima_biblioteca": "MNEMOS", "tema": "sepia" }"#,
        )
        .unwrap();
        let config = Configuracion::leer(dir.path());
        assert_eq!(config.tema, Tema::Sistema);
        assert_eq!(config.ultima_biblioteca, Some(PathBuf::from("MNEMOS")));
    }

    #[test]
    fn recuerda_el_tema() {
        let dir = tempfile::tempdir().unwrap();
        for tema in [Tema::Claro, Tema::Oscuro, Tema::Sistema] {
            let config = Configuracion {
                tema,
                ..Default::default()
            };
            config.guardar(dir.path()).unwrap();
            assert_eq!(Configuracion::leer(dir.path()).tema, tema);
        }
        let texto = fs::read_to_string(dir.path().join(ARCHIVO)).unwrap();
        assert!(texto.contains(r#""tema": "sistema""#), "{texto}");
    }

    #[test]
    fn el_guion_inicial_solo_existe_si_se_fuerza_un_tema() {
        assert_eq!(Tema::Sistema.guion_inicial(), None);
        assert_eq!(Tema::Sistema.nativo(), None);
        let guion = Tema::Oscuro.guion_inicial().unwrap();
        assert!(guion.contains(r#"("oscuro")"#), "{guion}");
        assert!(guion.contains("MutationObserver"));
        assert_eq!(Tema::Claro.nativo(), Some(tauri::Theme::Light));
    }

    #[test]
    fn cambiar_un_campo_conserva_los_demas() {
        let dir = tempfile::tempdir().unwrap();
        let biblioteca = PathBuf::from("/media/disco/Biblioteca");
        Configuracion::cambiar(dir.path(), |c| {
            c.ultima_biblioteca = Some(biblioteca.clone())
        })
        .unwrap();
        Configuracion::cambiar(dir.path(), |c| c.tema = Tema::Oscuro).unwrap();
        assert_eq!(
            Configuracion::leer(dir.path()),
            Configuracion {
                ultima_biblioteca: Some(biblioteca.clone()),
                tema: Tema::Oscuro,
                diapositivas: Diapositivas::default(),
            }
        );
        Configuracion::cambiar(dir.path(), |c| c.ultima_biblioteca = None).unwrap();
        assert_eq!(Configuracion::leer(dir.path()).tema, Tema::Oscuro);
    }

    #[test]
    fn una_configuracion_antigua_sin_pase_usa_5_segundos_en_orden() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(ARCHIVO),
            r#"{ "ultima_biblioteca": "MNEMOS", "tema": "oscuro" }"#,
        )
        .unwrap();
        let config = Configuracion::leer(dir.path());
        assert_eq!(
            config.diapositivas,
            Diapositivas {
                segundos: 5,
                aleatorio: false
            }
        );
        assert_eq!(config.tema, Tema::Oscuro);
        assert_eq!(config.ultima_biblioteca, Some(PathBuf::from("MNEMOS")));
    }

    #[test]
    fn unos_segundos_desconocidos_se_leen_como_5_sin_perder_lo_demas() {
        let dir = tempfile::tempdir().unwrap();
        for segundos in ["7", "0", "300", "-3", "2.5", r#""diez""#, "null"] {
            fs::write(
                dir.path().join(ARCHIVO),
                format!(
                    r#"{{ "tema": "claro", "diapositivas": {{ "segundos": {segundos}, "aleatorio": true }} }}"#
                ),
            )
            .unwrap();
            let config = Configuracion::leer(dir.path());
            assert_eq!(config.diapositivas.segundos, 5, "{segundos}");
            assert!(config.diapositivas.aleatorio, "{segundos}");
            assert_eq!(config.tema, Tema::Claro, "{segundos}");
        }
    }

    #[test]
    fn un_pase_danado_no_invalida_la_configuracion() {
        let dir = tempfile::tempdir().unwrap();
        for pase in [r#""rapido""#, "[]", r#"{ "aleatorio": "si" }"#, "{}"] {
            fs::write(
                dir.path().join(ARCHIVO),
                format!(r#"{{ "tema": "oscuro", "diapositivas": {pase} }}"#),
            )
            .unwrap();
            let config = Configuracion::leer(dir.path());
            assert_eq!(config.diapositivas, Diapositivas::default(), "{pase}");
            assert_eq!(config.tema, Tema::Oscuro, "{pase}");
        }
    }

    #[test]
    fn recuerda_el_pase() {
        let dir = tempfile::tempdir().unwrap();
        for segundos in SEGUNDOS_PASE {
            Configuracion::cambiar(dir.path(), |c| {
                c.diapositivas = Diapositivas::nuevos(segundos, segundos == 10)
            })
            .unwrap();
            let pase = Configuracion::leer(dir.path()).diapositivas;
            assert_eq!(pase.segundos, segundos);
            assert_eq!(pase.aleatorio, segundos == 10);
        }
        let texto = fs::read_to_string(dir.path().join(ARCHIVO)).unwrap();
        assert!(texto.contains(r#""segundos": 10"#), "{texto}");
        assert!(texto.contains(r#""aleatorio": true"#), "{texto}");
    }

    #[test]
    fn guardar_unos_segundos_no_validos_guarda_5() {
        assert_eq!(Diapositivas::nuevos(4, true).segundos, 5);
        assert!(Diapositivas::nuevos(4, true).aleatorio);
        assert_eq!(Diapositivas::nuevos(3, false).segundos, 3);
    }

    /// Las claves del JSON son las que espera `AjustesDiapositivas` en
    /// `biblioteca.ts`.
    #[test]
    fn el_pase_tiene_los_campos_de_la_interfaz() {
        assert_eq!(
            serde_json::to_value(Diapositivas::default()).unwrap(),
            serde_json::json!({ "segundos": 5, "aleatorio": false })
        );
    }
}
