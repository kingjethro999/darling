//! Weather without a key: Open-Meteo's geocoding and forecast APIs (isair/jarvis' weather
//! tool). A named place wins; with none, the user's approximate area from their network
//! address (cached for an hour, only asked for when weather is wanted). Daily rows carry
//! their weekday in the place's own calendar, and the place's local time comes back too.

use chrono::{Datelike, NaiveDate};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub region: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    pub fn label(&self) -> String {
        [&self.name, &self.region, &self.country]
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

static AREA: Mutex<Option<(Place, Instant)>> = Mutex::new(None);
const AREA_TTL: Duration = Duration::from_secs(3600);
const TIMEOUT: Duration = Duration::from_secs(12);

/// WMO weather interpretation codes (Open-Meteo's `weather_code`) in plain words.
pub fn describe(code: i64) -> &'static str {
    match code {
        0 => "clear sky",
        1 => "mainly clear",
        2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51 | 53 | 55 => "drizzle",
        56 | 57 => "freezing drizzle",
        61 => "light rain",
        63 => "rain",
        65 => "heavy rain",
        66 | 67 => "freezing rain",
        71 => "light snow",
        73 => "snow",
        75 => "heavy snow",
        77 => "snow grains",
        80 => "light showers",
        81 => "showers",
        82 => "violent showers",
        85 | 86 => "snow showers",
        95 => "thunderstorm",
        96 | 99 => "thunderstorm with hail",
        _ => "unknown conditions",
    }
}

/// The first geocoding match, as a place.
pub fn parse_geocode(v: &Value) -> Option<Place> {
    let r = v["results"].as_array()?.first()?;
    Some(Place {
        name: r["name"].as_str()?.to_string(),
        region: r["admin1"].as_str().unwrap_or("").to_string(),
        country: r["country"].as_str().unwrap_or("").to_string(),
        lat: r["latitude"].as_f64()?,
        lon: r["longitude"].as_f64()?,
    })
}

/// "Lagos, Nigeria" → Open-Meteo searches the first part; the rest picks among matches.
pub async fn geocode(http: &Client, query: &str) -> Result<Place, String> {
    let mut parts = query.split(',').map(str::trim).filter(|s| !s.is_empty());
    let name = parts.next().ok_or("No place given")?;
    let qualifiers: Vec<String> = parts.map(str::to_lowercase).collect();
    let v: Value = http
        .get(
            reqwest::Url::parse_with_params(
                "https://geocoding-api.open-meteo.com/v1/search",
                &[
                    ("name", name),
                    ("count", "10"),
                    ("language", "en"),
                    ("format", "json"),
                ],
            )
            .map_err(|e| e.to_string())?,
        )
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let results = v["results"].as_array().cloned().unwrap_or_default();
    // With "Paris, Texas", prefer the match whose region or country fits the qualifier.
    let best = results
        .iter()
        .find(|r| {
            !qualifiers.is_empty()
                && qualifiers.iter().all(|q| {
                    ["admin1", "country", "country_code"].iter().any(|k| {
                        r[*k]
                            .as_str()
                            .is_some_and(|x| x.to_lowercase().starts_with(q.as_str()))
                    })
                })
        })
        .or(results.first())
        .cloned();
    best.and_then(|r| parse_geocode(&json!({ "results": [r] })))
        .ok_or_else(|| format!("I couldn't find a place called {query}."))
}

/// The user's approximate area from their public network address (two keyless services).
pub async fn approximate_area(http: &Client) -> Result<Place, String> {
    if let Some((p, at)) = AREA.lock().unwrap_or_else(|e| e.into_inner()).clone()
        && at.elapsed() < AREA_TTL
    {
        return Ok(p);
    }
    let fetch = |url: &'static str| async move {
        http.get(url)
            .timeout(TIMEOUT)
            .send()
            .await
            .ok()?
            .json::<Value>()
            .await
            .ok()
    };
    let place = match fetch("https://ipapi.co/json/").await.and_then(|v| {
        Some(Place {
            name: v["city"].as_str()?.to_string(),
            region: v["region"].as_str().unwrap_or("").to_string(),
            country: v["country_name"].as_str().unwrap_or("").to_string(),
            lat: v["latitude"].as_f64()?,
            lon: v["longitude"].as_f64()?,
        })
    }) {
        Some(p) => Some(p),
        None => fetch("https://ipwho.is/").await.and_then(|v| {
            Some(Place {
                name: v["city"].as_str()?.to_string(),
                region: v["region"].as_str().unwrap_or("").to_string(),
                country: v["country"].as_str().unwrap_or("").to_string(),
                lat: v["latitude"].as_f64()?,
                lon: v["longitude"].as_f64()?,
            })
        }),
    }
    .ok_or("I couldn't work out where you are. Tell me the city.")?;
    *AREA.lock().unwrap_or_else(|e| e.into_inner()) = Some((place.clone(), Instant::now()));
    Ok(place)
}

/// Shapes Open-Meteo's forecast into what the model needs: now, then one row per day.
pub fn summarize(v: &Value, place: &Place, imperial: bool) -> Value {
    let (t, w) = if imperial {
        ("°F", "mph")
    } else {
        ("°C", "km/h")
    };
    let c = &v["current"];
    let d = &v["daily"];
    let col = |k: &str| d[k].as_array().cloned().unwrap_or_default();
    let (dates, codes, hi, lo, rain, rise, set) = (
        col("time"),
        col("weather_code"),
        col("temperature_2m_max"),
        col("temperature_2m_min"),
        col("precipitation_probability_max"),
        col("sunrise"),
        col("sunset"),
    );
    let days: Vec<Value> = dates
        .iter()
        .enumerate()
        .map(|(i, date)| {
            let ds = date.as_str().unwrap_or("");
            // The weekday in the forecast place's calendar, not this computer's clock.
            let weekday = NaiveDate::parse_from_str(ds, "%Y-%m-%d")
                .ok()
                .map(|d| d.weekday().to_string());
            json!({
                "date": ds,
                "weekday": weekday,
                "conditions": codes.get(i).and_then(Value::as_i64).map(describe),
                "high": hi.get(i).map(|x| format!("{x}{t}")),
                "low": lo.get(i).map(|x| format!("{x}{t}")),
                "rain_chance": rain.get(i).filter(|x| !x.is_null()).map(|x| format!("{x}%")),
                "sunrise": rise.get(i).and_then(Value::as_str).and_then(|s| s.split('T').nth(1)),
                "sunset": set.get(i).and_then(Value::as_str).and_then(|s| s.split('T').nth(1)),
            })
        })
        .collect();
    json!({
        "ok": c.is_object(),
        "place": place.label(),
        "local_time": c["time"].as_str().map(|s| s.replace('T', " ")),
        "timezone": v["timezone"],
        "now": {
            "conditions": c["weather_code"].as_i64().map(describe),
            "temperature": c["temperature_2m"].as_f64().map(|x| format!("{x}{t}")),
            "feels_like": c["apparent_temperature"].as_f64().map(|x| format!("{x}{t}")),
            "humidity": c["relative_humidity_2m"].as_f64().map(|x| format!("{x}%")),
            "wind": c["wind_speed_10m"].as_f64().map(|x| format!("{x} {w}")),
            "is_day": c["is_day"].as_i64().map(|x| x == 1),
        },
        "days": days,
    })
}

/// Current weather and a forecast of `days` (1–16) for a place, or for the user's area.
pub async fn weather(
    http: &Client,
    location: Option<&str>,
    days: u32,
    imperial: bool,
) -> Result<Value, String> {
    let (place, approximate) = match location.map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) => (geocode(http, l).await?, false),
        None => (approximate_area(http).await?, true),
    };
    let mut q: Vec<(&str, String)> = vec![
        ("latitude", place.lat.to_string()),
        ("longitude", place.lon.to_string()),
        (
            "current",
            "temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day".into(),
        ),
        (
            "daily",
            "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset".into(),
        ),
        ("timezone", "auto".into()),
        ("forecast_days", days.clamp(1, 16).to_string()),
    ];
    if imperial {
        q.push(("temperature_unit", "fahrenheit".into()));
        q.push(("wind_speed_unit", "mph".into()));
    }
    let v: Value = http
        .get(
            reqwest::Url::parse_with_params("https://api.open-meteo.com/v1/forecast", &q)
                .map_err(|e| e.to_string())?,
        )
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(reason) = v["reason"].as_str() {
        return Err(format!("The weather service said: {reason}"));
    }
    let mut out = summarize(&v, &place, imperial);
    if approximate {
        out["note"] = json!(
            "Location is approximate (from the network). If it's wrong, ask the user for their city and remember it."
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            name: "Lagos".into(),
            region: "Lagos".into(),
            country: "Nigeria".into(),
            lat: 6.45,
            lon: 3.39,
        }
    }

    #[test]
    fn codes_and_geocode_parse() {
        assert_eq!(describe(0), "clear sky");
        assert_eq!(describe(95), "thunderstorm");
        assert_eq!(describe(1234), "unknown conditions");
        let v = json!({"results":[{"name":"Paris","admin1":"Île-de-France","country":"France","latitude":48.85,"longitude":2.35}]});
        let p = parse_geocode(&v).unwrap();
        assert_eq!(p.label(), "Paris, Île-de-France, France");
        assert!(parse_geocode(&json!({})).is_none());
    }

    #[test]
    fn summary_has_weekdays_units_and_local_time() {
        let v = json!({
            "timezone": "Africa/Lagos",
            "current": {"time":"2026-12-16T14:15","temperature_2m":31.2,"apparent_temperature":35.0,
                "relative_humidity_2m":70,"weather_code":2,"wind_speed_10m":12.5,"is_day":1},
            "daily": {"time":["2026-12-16","2026-12-17","bad-date"],"weather_code":[2,61,0],
                "temperature_2m_max":[32.0,30.1,29.0],"temperature_2m_min":[24.0,23.5,23.0],
                "precipitation_probability_max":[10,80,null],
                "sunrise":["2026-12-16T06:58","2026-12-17T06:59","x"],"sunset":["2026-12-16T18:40","2026-12-17T18:41","x"]}
        });
        let s = summarize(&v, &place(), false);
        assert_eq!(s["ok"], true);
        assert_eq!(s["local_time"], "2026-12-16 14:15");
        assert_eq!(s["now"]["temperature"], "31.2°C");
        assert_eq!(s["now"]["conditions"], "partly cloudy");
        assert_eq!(s["days"][0]["weekday"], "Wed");
        assert_eq!(s["days"][1]["conditions"], "light rain");
        assert_eq!(s["days"][1]["rain_chance"], "80%");
        assert_eq!(s["days"][0]["sunrise"], "06:58");
        // A malformed date keeps its readings but gets no invented weekday.
        assert!(s["days"][2]["weekday"].is_null());
        assert_eq!(s["days"][2]["high"], "29.0°C");
        let f = summarize(&v, &place(), true);
        assert_eq!(f["now"]["wind"], "12.5 mph");
    }
}
