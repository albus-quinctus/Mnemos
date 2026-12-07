//! Lista de ciudades incluida en la aplicación (spec 026) y búsqueda de la
//! ciudad más cercana a unas coordenadas, sin conexión.
//!
//! Los datos (GeoNames vía `all-the-cities` y `cities.json`, CC BY 4.0; ver `docs/terceros.md`)
//! van comprimidos dentro del ejecutable y se descomprimen la primera vez que
//! se necesitan. Se indexan en una rejilla de celdas de 1° x 1°: para cada
//! consulta solo se miran las celdas que pueden tener algo a 50 km o menos.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;

static CIUDADES_GZ: &[u8] = include_bytes!("../data/lugares.tsv.gz");
static PAISES_TSV: &str = include_str!("../data/paises-es.tsv");

/// Distancia máxima, en kilómetros, a la que una ciudad cuenta como el lugar
/// de unas coordenadas.
pub const MAX_PLACE_KM: f64 = 50.0;

/// Radio medio de la Tierra en kilómetros.
const RADIO_TIERRA_KM: f64 = 6371.0088;
const FILAS: usize = 180;
const COLUMNAS: usize = 360;

/// Una ciudad de la lista.
#[derive(Debug, Clone, PartialEq)]
pub struct City {
    /// Nombre de GeoNames (normalmente el local).
    pub name: Box<str>,
    /// Región (división administrativa de primer nivel); vacía si no consta.
    pub region: &'static str,
    /// Código de país ISO 3166-1 alfa-2.
    pub country_code: &'static str,
    /// Nombre del país en español.
    pub country: &'static str,
    pub latitude: f64,
    pub longitude: f64,
    /// Habitantes según GeoNames, redondeados a dos cifras (0 si no consta).
    pub population: u32,
}

struct Datos {
    ciudades: Vec<City>,
    /// Índices de `ciudades` ordenados por celda; `inicios[c]..inicios[c + 1]`
    /// son los de la celda `c` (fila * 360 + columna).
    inicios: Vec<u32>,
    indices: Vec<u32>,
}

static DATOS: OnceLock<Datos> = OnceLock::new();

fn datos() -> &'static Datos {
    DATOS.get_or_init(cargar)
}

/// Devuelve una copia con vida `'static` del texto, sin repetir las ya vistas.
fn internar(tabla: &mut HashMap<String, &'static str>, texto: &str) -> &'static str {
    if let Some(&s) = tabla.get(texto) {
        return s;
    }
    let s: &'static str = Box::leak(texto.to_owned().into_boxed_str());
    tabla.insert(texto.to_owned(), s);
    s
}

fn celda(lat: f64, lon: f64) -> usize {
    let fila = ((lat + 90.0).floor().max(0.0) as usize).min(FILAS - 1);
    let col = ((lon + 180.0).floor().max(0.0) as usize).min(COLUMNAS - 1);
    fila * COLUMNAS + col
}

fn cargar() -> Datos {
    let mut paises: HashMap<&str, &str> = HashMap::new();
    for linea in PAISES_TSV.lines() {
        if let Some((codigo, nombre)) = linea.split_once('\t') {
            paises.insert(codigo, nombre);
        }
    }

    let mut texto = String::new();
    // Los datos van incluidos en el ejecutable: si fallaran, quedaría la lista vacía.
    if GzDecoder::new(CIUDADES_GZ)
        .read_to_string(&mut texto)
        .is_err()
    {
        texto.clear();
    }

    let mut internas: HashMap<String, &'static str> = HashMap::new();
    let mut ciudades = Vec::with_capacity(texto.len() / 40);
    for linea in texto.lines() {
        let mut campos = linea.split('\t');
        let (Some(nombre), Some(lat), Some(lon), Some(codigo), Some(region)) = (
            campos.next(),
            campos.next(),
            campos.next(),
            campos.next(),
            campos.next(),
        ) else {
            continue;
        };
        let population = campos.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let (Ok(latitude), Ok(longitude)) = (lat.parse::<f64>(), lon.parse::<f64>()) else {
            continue;
        };
        if !coordenadas_validas(latitude, longitude) {
            continue;
        }
        let country = paises.get(codigo).copied().unwrap_or(codigo);
        ciudades.push(City {
            name: nombre.into(),
            region: internar(&mut internas, region),
            country_code: internar(&mut internas, codigo),
            country: internar(&mut internas, country),
            latitude,
            longitude,
            population,
        });
    }
    ciudades.shrink_to_fit();

    // Ordenación por conteo (CSR) de las ciudades por celda.
    let mut inicios = vec![0u32; FILAS * COLUMNAS + 1];
    for c in &ciudades {
        inicios[celda(c.latitude, c.longitude) + 1] += 1;
    }
    for i in 0..FILAS * COLUMNAS {
        inicios[i + 1] += inicios[i];
    }
    let mut siguiente = inicios.clone();
    let mut indices = vec![0u32; ciudades.len()];
    for (i, c) in ciudades.iter().enumerate() {
        let k = celda(c.latitude, c.longitude);
        indices[siguiente[k] as usize] = i as u32;
        siguiente[k] += 1;
    }
    Datos {
        ciudades,
        inicios,
        indices,
    }
}

fn coordenadas_validas(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0
}

/// Distancia sobre la esfera (haversine) en kilómetros.
fn distancia_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (f1, f2) = (lat1.to_radians(), lat2.to_radians());
    let df = f2 - f1;
    let dl = (lon2 - lon1).to_radians();
    let a = (df / 2.0).sin().powi(2) + f1.cos() * f2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * RADIO_TIERRA_KM * a.sqrt().min(1.0).asin()
}

/// Número de celdas de longitud a cada lado de la del punto que hay que mirar
/// para cubrir `MAX_PLACE_KM` en la banda de latitudes `lat_min..=lat_max`.
/// `None` significa toda la banda.
fn media_anchura(lat_min: f64, lat_max: f64) -> Option<usize> {
    let peor = lat_min.abs().max(lat_max.abs());
    let angulo = MAX_PLACE_KM / RADIO_TIERRA_KM;
    // A esa latitud el círculo de búsqueda llega a un polo o lo rodea.
    if peor.to_radians() + angulo >= std::f64::consts::FRAC_PI_2 {
        return None;
    }
    let dlon = (angulo.sin() / peor.to_radians().cos()).asin().to_degrees();
    let celdas = dlon.ceil() as usize + 1;
    (2 * celdas + 1 < COLUMNAS).then_some(celdas)
}

/// Ventaja de una ciudad por su tamaño: 1 hasta 1000 habitantes, 2 con
/// 10 000, 3 con 100 000, unos 4,4 con dos millones. Se divide la distancia
/// entre ella para que una foto del centro de Roma quede en «Rome» y no en el
/// Vaticano o en el pueblo de al lado, cuyo punto en la lista está más cerca.
fn peso(population: u32) -> f64 {
    (f64::from(population.max(1)).log10() - 2.0).max(1.0)
}

/// Puntuación de una ciudad a `km` kilómetros: menor es mejor.
fn puntuacion(km: f64, ciudad: &City) -> f64 {
    km / peso(ciudad.population)
}

/// La ciudad que corresponde a las coordenadas y su distancia real en
/// kilómetros, entre las que están a `MAX_PLACE_KM` o menos: la más cercana
/// dando ventaja a las grandes (distancia dividida por [`peso`]). Devuelve `None` si no hay ninguna tan
/// cerca o si las coordenadas no son válidas (NaN, fuera de rango).
pub fn nearest_city(lat: f64, lon: f64) -> Option<(&'static City, f64)> {
    if !coordenadas_validas(lat, lon) {
        return None;
    }
    let d = datos();
    let fila = celda(lat, lon) / COLUMNAS;
    let col = celda(lat, lon) % COLUMNAS;

    // Medio grado de latitud sobra para 50 km (≈ 0,45°); una celda a cada lado basta.
    let f_ini = fila.saturating_sub(1);
    let f_fin = (fila + 1).min(FILAS - 1);
    let lat_min = f_ini as f64 - 90.0;
    let lat_max = f_fin as f64 + 1.0 - 90.0;
    let ancho = media_anchura(lat_min, lat_max);

    let mut mejor: Option<(&'static City, f64, f64)> = None;
    let mut mirar = |f: usize, c: usize| {
        let k = f * COLUMNAS + c;
        for &i in &d.indices[d.inicios[k] as usize..d.inicios[k + 1] as usize] {
            let ciudad = &d.ciudades[i as usize];
            let km = distancia_km(lat, lon, ciudad.latitude, ciudad.longitude);
            let p = puntuacion(km, ciudad);
            if km <= MAX_PLACE_KM && mejor.is_none_or(|(_, _, m)| p < m) {
                mejor = Some((ciudad, km, p));
            }
        }
    };
    for f in f_ini..=f_fin {
        match ancho {
            None => (0..COLUMNAS).for_each(|c| mirar(f, c)),
            Some(n) => {
                for delta in -(n as isize)..=(n as isize) {
                    let c = (col as isize + delta).rem_euclid(COLUMNAS as isize) as usize;
                    mirar(f, c);
                }
            }
        }
    }
    mejor.map(|(c, km, _)| (c, km))
}

/// Número de ciudades cargadas.
pub fn city_count() -> usize {
    datos().ciudades.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn cerca(lat: f64, lon: f64) -> &'static City {
        nearest_city(lat, lon).expect("debería haber ciudad").0
    }

    #[test]
    fn oviedo() {
        let (c, km) = nearest_city(43.3603, -5.8448).unwrap();
        assert_eq!(&*c.name, "Oviedo");
        assert_eq!(c.region, "Asturias");
        assert_eq!(c.country, "España");
        assert_eq!(c.country_code, "ES");
        assert!(km < 1.0);
    }

    #[test]
    fn gijon() {
        let c = cerca(43.5322, -5.6611);
        assert_eq!(&*c.name, "Gijón");
        assert_eq!(c.region, "Asturias");
    }

    #[test]
    fn mar_abierto_sin_lugar() {
        assert!(nearest_city(40.0, -40.0).is_none());
    }

    #[test]
    fn antimeridiano() {
        // Suva (Fiyi) está a 178,4°E, cerca del antimeridiano.
        assert_eq!(&*cerca(-18.1368, 178.4253).name, "Suva");
        // Chukotka: Beringovskiy está en 179,35° y Egvekinot en -179,1°.
        let c = cerca(63.0, 179.9);
        assert_eq!(&*c.name, "Beringovskiy");
        // Desde el lado oeste del antimeridiano se encuentra una ciudad del este.
        let (c, km) = nearest_city(63.0610, -179.9).unwrap();
        assert_eq!(&*c.name, "Beringovskiy");
        assert!(km < 50.0);
        // Desde el lado este (179,9°E) se llega a Egvekinot, que está en -179,1°.
        let (c, km) = nearest_city(66.3232, 179.9).unwrap();
        assert_eq!(&*c.name, "Egvekinot");
        assert!(km < 50.0);
        // Longitud exactamente 180 y -180.
        assert!(nearest_city(63.0, 180.0).is_some());
        assert!(nearest_city(63.0, -180.0).is_some());
    }

    #[test]
    fn polos_sin_panico() {
        for (lat, lon) in [
            (90.0, 0.0),
            (-90.0, 0.0),
            (90.0, 180.0),
            (-90.0, -180.0),
            (89.9, 45.0),
        ] {
            assert!(nearest_city(lat, lon).is_none());
        }
        // Cerca de un polo hay que recorrer toda la banda: Longyearbyen (78°N) sí se encuentra.
        let c = cerca(78.22, 15.63);
        assert_eq!(c.country_code, "SJ");
        // Alert (Canadá) está a 82,5°N; nada cercano a 85°N.
        assert!(nearest_city(85.0, -60.0).is_none());
    }

    #[test]
    fn coordenadas_invalidas() {
        for (lat, lon) in [
            (f64::NAN, 0.0),
            (0.0, f64::NAN),
            (f64::INFINITY, 0.0),
            (91.0, 0.0),
            (-91.0, 0.0),
            (0.0, 181.0),
            (0.0, -181.0),
        ] {
            assert!(nearest_city(lat, lon).is_none(), "{lat},{lon}");
        }
    }

    #[test]
    fn frontera_hendaya() {
        // Lado francés del Bidasoa: Hendaye; Irún queda al otro lado.
        let c = cerca(43.3581, -1.7744);
        assert_eq!(&*c.name, "Hendaye");
        assert_eq!(c.country, "Francia");
        let c = cerca(43.3390, -1.7890);
        assert_eq!(c.country_code, "ES");
    }

    #[test]
    fn las_grandes_ganan_a_los_vecinos_pequenos() {
        // Piazza Navona: el punto de «Vatican City» está más cerca que el de «Rome».
        assert_eq!(&*cerca(41.8986, 12.4768).name, "Rome");
        // Plaza de San Pedro: sí es el Vaticano.
        assert_eq!(cerca(41.9022, 12.4568).country_code, "VA");
        // Centro de Madrid y de Oviedo, con municipios pequeños alrededor.
        assert_eq!(&*cerca(40.4200, -3.7050).name, "Madrid");
        assert_eq!(&*cerca(43.3614, -5.8494).name, "Oviedo");
        // En Lugones (pueblo junto a Oviedo) gana Lugones.
        assert_eq!(&*cerca(43.4027, -5.8122).name, "Lugones");
    }

    #[test]
    fn respeta_el_limite() {
        let (c, km) = nearest_city(43.3603, -5.8448).unwrap();
        assert!(km <= MAX_PLACE_KM);
        // Un punto a ~0,6° de latitud (≈ 67 km) de cualquier ciudad cercana del Cantábrico.
        assert!(nearest_city(44.3, -5.8).is_none(), "{}", c.name);
    }

    #[test]
    fn la_rejilla_coincide_con_la_fuerza_bruta() {
        let d = datos();
        // Puntos repartidos, incluidas latitudes altas y el antimeridiano.
        let mut semilla = 12345u64;
        let mut aleatorio = || {
            semilla = semilla
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (semilla >> 11) as f64 / (1u64 << 53) as f64
        };
        for i in 0..400 {
            let base = &d.ciudades[(aleatorio() * d.ciudades.len() as f64) as usize];
            let lat = (base.latitude + (aleatorio() - 0.5) * 0.8).clamp(-90.0, 90.0);
            let mut lon = base.longitude + (aleatorio() - 0.5) * 1.2;
            if lon > 180.0 {
                lon -= 360.0;
            } else if lon < -180.0 {
                lon += 360.0;
            }
            let esperado = d
                .ciudades
                .iter()
                .map(|c| (c, distancia_km(lat, lon, c.latitude, c.longitude)))
                .filter(|(_, km)| *km <= MAX_PLACE_KM)
                .min_by(|a, b| puntuacion(a.1, a.0).total_cmp(&puntuacion(b.1, b.0)));
            let obtenido = nearest_city(lat, lon);
            assert_eq!(
                esperado.map(|(c, _)| std::ptr::from_ref(c)),
                obtenido.map(|(c, _)| std::ptr::from_ref(c)),
                "punto {i}: {lat},{lon}"
            );
        }
    }

    #[test]
    fn todos_los_paises_tienen_nombre() {
        let mut nombres = HashMap::new();
        for l in PAISES_TSV.lines() {
            let (c, n) = l.split_once('\t').unwrap();
            nombres.insert(c, n);
        }
        for c in &datos().ciudades {
            let n = nombres.get(c.country_code);
            assert!(n.is_some(), "falta {}", c.country_code);
            assert_ne!(c.country, c.country_code, "sin nombre: {}", c.country_code);
        }
        assert_eq!(nombres["XK"], "Kosovo");
    }

    #[test]
    fn la_lista_esta_completa() {
        assert!(city_count() > 125_000);
    }

    /// Mide la primera carga: `cargo test -p mnemos-core --release geodata -- --ignored --nocapture`.
    #[test]
    #[ignore = "medición manual"]
    fn mide_la_primera_carga() {
        let t = Instant::now();
        let n = city_count();
        let carga = t.elapsed();
        let t = Instant::now();
        let _ = nearest_city(43.3603, -5.8448);
        let consulta = t.elapsed();
        let d = datos();
        let mut cadenas = 0usize;
        for c in &d.ciudades {
            cadenas += c.name.len();
        }
        let bytes = d.ciudades.capacity() * std::mem::size_of::<City>()
            + cadenas
            + (d.inicios.len() + d.indices.len()) * 4;
        println!(
            "{n} ciudades; carga {carga:?}; consulta {consulta:?}; memoria aprox. {:.1} MiB",
            bytes as f64 / 1048576.0
        );
    }
}
