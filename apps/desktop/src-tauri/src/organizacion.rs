//! Comandos de la spec 006: vistas Fotos, Favoritos, Archivo (y Papelera, spec
//! 015), selección
//! múltiple, favoritos, archivo y títulos de día. Solo cambian la base de
//! datos; ninguno toca los archivos.

use mnemos_core::{
    Alcance, DayTitle, Library, Month, Movidas, Scope, SearchFilters, SearchQuery, TimelineCursor,
    TimelinePage, View,
};
use serde::Deserialize;
use tauri::State;

use crate::{OpenLibrary, tiempos, with_library, with_library_mut};

/// Consulta de una búsqueda: solo el texto (`"playa"`) o el texto con los
/// filtros del panel (`{"texto": "playa", "filtros": {...}}`).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ConsultaBusqueda {
    Texto(String),
    ConFiltros {
        texto: String,
        #[serde(default)]
        filtros: SearchFilters,
    },
}

impl ConsultaBusqueda {
    pub(crate) fn consulta(&self) -> SearchQuery {
        match self {
            ConsultaBusqueda::Texto(texto) => SearchQuery::parse(texto),
            ConsultaBusqueda::ConFiltros { texto, filtros } => {
                let mut c = SearchQuery::parse(texto);
                c.filters = filtros.clone();
                c
            }
        }
    }
}

/// Dónde se selecciona: `{"vista": "favoritos"}`, `{"busqueda": "playa"}` o
/// `{"busqueda": {"texto": "playa", "filtros": {...}}}`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ambito {
    Vista(View),
    Busqueda(ConsultaBusqueda),
}

impl Ambito {
    /// Llama a `f` con el `Scope` del núcleo; la consulta de la búsqueda
    /// tiene que vivir mientras dure la llamada.
    fn con_scope<T>(&self, f: impl FnOnce(Scope<'_>) -> T) -> T {
        match self {
            Ambito::Vista(vista) => f(Scope::View(*vista)),
            Ambito::Busqueda(consulta) => f(Scope::Search(&consulta.consulta())),
        }
    }
}

/// Meses con fotos de una vista (Fotos sin archivadas, Favoritos o Archivo).
#[tauri::command(async)]
pub fn vista_meses(vista: View, estado: State<'_, OpenLibrary>) -> Result<Vec<Month>, String> {
    with_library(&estado, |lib| lib.view_months(vista))
}

/// Página de fotos de una vista, con el mismo cursor que `fotos`.
#[tauri::command(async)]
pub fn vista_fotos(
    vista: View,
    despues: Option<TimelineCursor>,
    limite: u32,
    estado: State<'_, OpenLibrary>,
) -> Result<TimelinePage, String> {
    let reloj = tiempos::empezar();
    let pagina = with_library(&estado, |lib| lib.view_page(vista, despues, limite))?;
    tiempos::pagina_servida(reloj, pagina.photos.len());
    Ok(pagina)
}

/// Añade a Favoritos (`favorito = true`) o quita. Devuelve los ids que han
/// cambiado, para «Deshacer». Sin `alcance` actúa sobre la pila entera.
#[tauri::command]
pub fn marcar_favoritos(
    ids: Vec<i64>,
    favorito: bool,
    alcance: Option<Alcance>,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<i64>, String> {
    let alcance = alcance.unwrap_or_default();
    with_library_mut(&estado, |lib| lib.set_favorite_in(&ids, favorito, alcance))
}

/// Archiva (`archivar = true`) o desarchiva. Devuelve lo que hace falta para
/// «Deshacer» con `deshacer_movidas`. Sin `alcance` actúa sobre la pila
/// entera.
#[tauri::command]
pub fn archivar(
    ids: Vec<i64>,
    archivar: bool,
    alcance: Option<Alcance>,
    estado: State<'_, OpenLibrary>,
) -> Result<Movidas, String> {
    let alcance = alcance.unwrap_or_default();
    with_library_mut(&estado, |lib| lib.set_archived_in(&ids, archivar, alcance))
}

/// Ids de todo el ámbito, en el orden de la cuadrícula (`Ctrl` + `A`).
#[tauri::command]
pub fn seleccionar_todo(
    ambito: Ambito,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<i64>, String> {
    with_library(&estado, |lib| ambito.con_scope(|s| lib.select_all(s)))
}

/// Ids de un día (`"2024-10-12"`, hora local) dentro del ámbito.
#[tauri::command]
pub fn seleccionar_dia(
    ambito: Ambito,
    dia: String,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<i64>, String> {
    with_library(&estado, |lib| ambito.con_scope(|s| lib.select_day(s, &dia)))
}

/// Ids entre dos fotos del ámbito, ambas incluidas (`Mayús` + clic).
#[tauri::command]
pub fn seleccionar_rango(
    ambito: Ambito,
    desde: TimelineCursor,
    hasta: TimelineCursor,
    estado: State<'_, OpenLibrary>,
) -> Result<Vec<i64>, String> {
    with_library(&estado, |lib| {
        ambito.con_scope(|s| lib.select_range(s, desde, hasta))
    })
}

/// Todos los títulos de día de la biblioteca.
#[tauri::command(async)]
pub fn titulos_dia(estado: State<'_, OpenLibrary>) -> Result<Vec<DayTitle>, String> {
    with_library(&estado, Library::day_titles)
}

/// Guarda el título de un día y devuelve cómo ha quedado (`null` si se ha
/// borrado).
#[tauri::command]
pub fn poner_titulo_dia(
    dia: String,
    titulo: String,
    estado: State<'_, OpenLibrary>,
) -> Result<Option<String>, String> {
    with_library(&estado, |lib| lib.set_day_title(&dia, &titulo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_ambito_se_lee_de_json() {
        let vista: Ambito = serde_json::from_str(r#"{"vista": "archivo"}"#).unwrap();
        assert!(matches!(vista, Ambito::Vista(View::Archive)));
        let busqueda: Ambito = serde_json::from_str(r#"{"busqueda": "playa 2024"}"#).unwrap();
        assert!(matches!(
            busqueda,
            Ambito::Busqueda(ConsultaBusqueda::Texto(ref t)) if t == "playa 2024"
        ));
        let papelera: Ambito = serde_json::from_str(r#"{"vista": "papelera"}"#).unwrap();
        assert!(matches!(papelera, Ambito::Vista(View::Trash)));
    }

    #[test]
    fn el_ambito_de_busqueda_lee_texto_y_filtros() {
        let json = r#"{"busqueda": {"texto": "playa", "filtros": {"favoritas": true}}}"#;
        let ambito: Ambito = serde_json::from_str(json).unwrap();
        let Ambito::Busqueda(consulta) = &ambito else {
            panic!("debería ser una búsqueda");
        };
        let c = consulta.consulta();
        assert_eq!(c.words, vec!["playa".to_string()]);
        assert!(c.filters.favorites);

        // Sin `filtros`, la consulta no tiene ninguno.
        let sin: Ambito = serde_json::from_str(r#"{"busqueda": {"texto": "playa"}}"#).unwrap();
        let Ambito::Busqueda(consulta) = &sin else {
            panic!("debería ser una búsqueda");
        };
        assert!(consulta.consulta().filters.is_empty());
        // Con solo texto, tampoco.
        let texto: Ambito = serde_json::from_str(r#"{"busqueda": "playa"}"#).unwrap();
        let Ambito::Busqueda(consulta) = &texto else {
            panic!("debería ser una búsqueda");
        };
        assert!(consulta.consulta().filters.is_empty());
    }

    #[test]
    fn seleccionar_todo_aplica_los_filtros_del_ambito() {
        let dir = tempfile::tempdir().unwrap();
        let lib = Library::create(dir.path()).unwrap();
        // Biblioteca vacía: el ámbito con filtros se aplica sin error.
        let ambito: Ambito =
            serde_json::from_str(r#"{"busqueda": {"texto": "", "filtros": {"tipo": "raw"}}}"#)
                .unwrap();
        let ids = ambito.con_scope(|s| lib.select_all(s)).unwrap();
        assert!(ids.is_empty());
    }
}
