//! Browsing queries and decisions on SQLite.

use std::collections::HashSet;

use picturesque_app::analysis::technical::TechnicalAnalyzer;
use picturesque_app::library::{
    CameraFacet, CameraKey, Counted, FlagCount, PhotoFacets, PhotoPage, PhotoQuery, PhotoSort,
    PhotoSummary, PlaceFacet,
};
use picturesque_app::ports::catalog::CatalogError;
use picturesque_core::decision::{Decision, Flag, Rating};
use picturesque_core::metadata::{Camera, Orientation};
use picturesque_core::photo::PhotoId;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use super::{SqliteCatalog, storage};

/// A camera's make and model as stored (either may be missing).
type Spelling = (Option<String>, Option<String>);

/// The stored make and model of every camera that displays as `camera`
/// does (files spell one camera in different ways). Read from the camera
/// index, so it costs one row per distinct camera.
fn camera_spellings(conn: &Connection, camera: &CameraKey) -> Result<Vec<Spelling>, CatalogError> {
    let label = Camera::new(&camera.make, &camera.model).display_name();
    let mut stmt = conn
        .prepare_cached(
            "SELECT camera_make, camera_model FROM photo
             WHERE camera_make IS NOT NULL OR camera_model IS NOT NULL
             GROUP BY camera_make, camera_model",
        )
        .map_err(storage)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
            ))
        })
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?;
    Ok(rows
        .into_iter()
        .filter(|(make, model)| {
            Camera::new(
                make.as_deref().unwrap_or_default(),
                model.as_deref().unwrap_or_default(),
            )
            .display_name()
                == label
        })
        .collect())
}

/// SQL for the filters of `query`, with their parameters, including
/// collapsing series.
fn filters(
    conn: &Connection,
    query: &PhotoQuery,
) -> Result<(Vec<String>, Vec<Value>), CatalogError> {
    let spellings = match &query.camera {
        Some(camera) => camera_spellings(conn, camera)?,
        None => Vec::new(),
    };
    let (mut clauses, mut values) = photo_filters(query, &spellings, "p", "d");
    if query.collapse_series == Some(true) {
        // Hide a series member when a better-placed member of the same
        // series also matches: the best photo (chosen or ranked) first, then
        // by rank. Expanded series stay whole.
        let (inner, inner_values) = photo_filters(query, &spellings, "p2", "d2");
        let expanded = query.expanded_series.as_deref().unwrap_or_default();
        let mut clause = String::from(
            "NOT EXISTS (SELECT 1 FROM series_member me
                 JOIN series_member o ON o.series_id = me.series_id AND o.photo_id <> me.photo_id
                     AND ((o.best IS NOT NULL AND me.best IS NULL)
                          OR ((o.best IS NULL) = (me.best IS NULL) AND o.rank < me.rank))
                 JOIN photo p2 ON p2.id = o.photo_id
                 LEFT JOIN decision d2 ON d2.photo_id = p2.id
                 WHERE me.photo_id = p.id",
        );
        if !expanded.is_empty() {
            clause.push_str(&format!(
                " AND me.series_id NOT IN ({})",
                vec!["?"; expanded.len()].join(", ")
            ));
            values.extend(expanded.iter().map(|id| Value::Integer(*id)));
        }
        for c in &inner {
            clause.push_str(" AND ");
            clause.push_str(c);
        }
        clause.push(')');
        values.extend(inner_values);
        clauses.push(clause);
    }
    Ok((clauses, values))
}

/// SQL for the photo filters of `query`, for the photo table aliased `p`
/// and the decision table aliased `d`. `spellings` are the stored makes and
/// models of the camera filtered by (`camera_spellings`).
fn photo_filters(
    query: &PhotoQuery,
    spellings: &[Spelling],
    p: &str,
    d: &str,
) -> (Vec<String>, Vec<Value>) {
    let mut clauses = Vec::new();
    let mut values = Vec::new();
    let mut add = |clause: &str, vals: Vec<Value>| {
        clauses.push(realias(&realias(clause, "p", p), "d", d));
        values.extend(vals);
    };
    if let Some(from) = &query.from {
        add("p.captured_local >= ?", vec![Value::Text(from.clone())]);
    }
    if let Some(to) = &query.to {
        add(
            "p.captured_local < date(?, '+1 day')",
            vec![Value::Text(to.clone())],
        );
    }
    if let Some(cc) = &query.country_code {
        add("p.place_country_code = ?", vec![Value::Text(cc.clone())]);
    }
    if let Some(city) = &query.city {
        add("p.place_city = ?", vec![Value::Text(city.clone())]);
    }
    if query.camera.is_some() {
        // Every spelling of the camera (none: no photo matches).
        let text = |v: &Option<String>| v.clone().map_or(Value::Null, Value::Text);
        let any: Vec<&str> = spellings
            .iter()
            .map(|_| "(p.camera_make IS ? AND p.camera_model IS ?)")
            .collect();
        if any.is_empty() {
            add("0", Vec::new());
        } else {
            add(
                &format!("({})", any.join(" OR ")),
                spellings
                    .iter()
                    .flat_map(|(make, model)| [text(make), text(model)])
                    .collect(),
            );
        }
    }
    if let Some(lens) = &query.lens {
        add("p.lens = ?", vec![Value::Text(lens.clone())]);
    }
    let flags = query.flags.as_ref().filter(|f| !f.is_empty());
    let auto_picked = query.auto_picked == Some(true);
    if flags.is_some() || auto_picked {
        // Flags and auto-picked: photos matching any of them.
        let mut any = Vec::new();
        let mut vals = Vec::new();
        if let Some(flags) = flags {
            let marks = vec!["?"; flags.len()].join(", ");
            any.push(format!("coalesce(d.flag, 'unflagged') IN ({marks})"));
            vals.extend(flags.iter().map(|f| Value::Text(f.as_str().to_owned())));
        }
        if auto_picked {
            any.push(AUTO_PICKED_SQL.to_owned());
        }
        add(&format!("({})", any.join(" OR ")), vals);
    }
    for (field, min) in [
        ("sharpness", query.min_sharpness),
        ("exposure", query.min_exposure),
        ("noise", query.min_noise),
    ] {
        if let Some(min) = min {
            add(
                &format!("{} >= ?", score_sql(field)),
                vec![Value::Real(f64::from(min))],
            );
        }
    }
    if query.best_only == Some(true) {
        add(
            "NOT EXISTS (SELECT 1 FROM series_member bo WHERE bo.photo_id = p.id AND bo.best IS NULL)",
            Vec::new(),
        );
    }
    if let Some(ids) = &query.photo_ids {
        let marks = vec!["?"; ids.len()].join(", ");
        add(
            &format!("p.id IN ({marks})"),
            ids.iter().map(|id| Value::Integer(*id)).collect(),
        );
    }
    if let Some(min) = query.min_rating {
        add(
            "coalesce(d.rating, 0) >= ?",
            vec![Value::Integer(i64::from(min))],
        );
    }
    (clauses, values)
}

/// `sql` with the table alias `from` (as in `p.id`) renamed to `to`. Only
/// whole aliases change: `ap.photo_id` keeps its own alias `ap`.
fn realias(sql: &str, from: &str, to: &str) -> String {
    let pattern = format!("{from}.");
    let mut out = String::with_capacity(sql.len());
    let mut rest = sql;
    while let Some(at) = rest.find(&pattern) {
        let whole = rest[..at]
            .chars()
            .next_back()
            .or_else(|| out.chars().next_back())
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        out.push_str(&rest[..at]);
        out.push_str(if whole { to } else { from });
        out.push('.');
        rest = &rest[at + pattern.len()..];
    }
    out.push_str(rest);
    out
}

/// SQL for a technical score of photo `p`; NULL until analyzed (or when
/// analysis failed).
fn score_sql(field: &str) -> String {
    format!(
        "(SELECT json_extract(an.result, '$.{field}') FROM analysis an
          WHERE an.photo_id = p.id AND an.analyzer = '{}')",
        TechnicalAnalyzer::ID.name
    )
}

/// Whether photo `p` is auto-picked: a suggested keeper the user has not
/// flagged.
pub(super) const AUTO_PICKED_SQL: &str = "(coalesce(d.flag, 'unflagged') = 'unflagged'
     AND EXISTS (SELECT 1 FROM photo_score ap WHERE ap.photo_id = p.id AND ap.keeper = 1))";

/// SQL for a photo's combined quality score (`photo_score`); NULL until
/// computed.
const QUALITY_SQL: &str = "(SELECT ps.score FROM photo_score ps WHERE ps.photo_id = p.id)";

/// A position in a result list: the last row of the previous page.
#[derive(Debug, PartialEq)]
enum Cursor {
    Dated {
        local: String,
        id: i64,
    },
    Undated {
        id: i64,
    },
    Imported {
        id: i64,
    },
    /// `score` is `None` for photos not analyzed.
    Scored {
        score: Option<f64>,
        id: i64,
    },
}

impl Cursor {
    fn encode(&self) -> String {
        match self {
            Self::Dated { local, id } => format!("d|{local}|{id}"),
            Self::Undated { id } => format!("u|{id}"),
            Self::Imported { id } => format!("i|{id}"),
            Self::Scored { score, id } => match score {
                Some(score) => format!("s|{score}|{id}"),
                None => format!("s||{id}"),
            },
        }
    }

    fn decode(s: &str) -> Option<Self> {
        let mut parts = s.splitn(3, '|');
        match (parts.next()?, parts.next()?, parts.next()) {
            ("d", local, Some(id)) => Some(Self::Dated {
                local: local.to_owned(),
                id: id.parse().ok()?,
            }),
            ("u", id, None) => Some(Self::Undated {
                id: id.parse().ok()?,
            }),
            ("i", id, None) => Some(Self::Imported {
                id: id.parse().ok()?,
            }),
            ("s", score, Some(id)) => Some(Self::Scored {
                score: if score.is_empty() {
                    None
                } else {
                    Some(score.parse().ok().filter(|s: &f64| s.is_finite())?)
                },
                id: id.parse().ok()?,
            }),
            _ => None,
        }
    }

    /// SQL that keeps rows after this cursor in `sort` order.
    fn after(&self, sort: PhotoSort) -> Result<(String, Vec<Value>), CatalogError> {
        let (cmp, id_cmp) = match sort {
            PhotoSort::CapturedDesc => ("<", "<"),
            PhotoSort::CapturedAsc => (">", ">"),
            PhotoSort::ImportedDesc | PhotoSort::QualityDesc => ("<", "<"),
        };
        Ok(match (self, sort) {
            (Self::Imported { id }, PhotoSort::ImportedDesc) => {
                ("p.id < ?".into(), vec![Value::Integer(*id)])
            }
            (
                Self::Scored {
                    score: Some(score),
                    id,
                },
                PhotoSort::QualityDesc,
            ) => {
                let s = QUALITY_SQL;
                (
                    format!("({s} IS NULL OR {s} < ? OR ({s} = ? AND p.id < ?))"),
                    vec![
                        Value::Real(*score),
                        Value::Real(*score),
                        Value::Integer(*id),
                    ],
                )
            }
            (Self::Scored { score: None, id }, PhotoSort::QualityDesc) => (
                format!("({QUALITY_SQL} IS NULL AND p.id < ?)"),
                vec![Value::Integer(*id)],
            ),
            (Self::Dated { local, id }, PhotoSort::CapturedDesc | PhotoSort::CapturedAsc) => (
                format!(
                    "(p.captured_local IS NULL OR p.captured_local {cmp} ? OR (p.captured_local = ? AND p.id {id_cmp} ?))"
                ),
                vec![
                    Value::Text(local.clone()),
                    Value::Text(local.clone()),
                    Value::Integer(*id),
                ],
            ),
            (Self::Undated { id }, PhotoSort::CapturedDesc | PhotoSort::CapturedAsc) => (
                format!("(p.captured_local IS NULL AND p.id {id_cmp} ?)"),
                vec![Value::Integer(*id)],
            ),
            _ => {
                return Err(CatalogError::Storage(
                    "cursor does not match the sort order".into(),
                ));
            }
        })
    }
}

fn order_by(sort: PhotoSort) -> String {
    match sort {
        PhotoSort::CapturedDesc => {
            "p.captured_local IS NULL, p.captured_local DESC, p.id DESC".into()
        }
        PhotoSort::CapturedAsc => "p.captured_local IS NULL, p.captured_local ASC, p.id ASC".into(),
        PhotoSort::ImportedDesc => "p.id DESC".into(),
        PhotoSort::QualityDesc => "quality IS NULL, quality DESC, p.id DESC".into(),
    }
}

pub(super) const FROM: &str = "FROM photo p LEFT JOIN decision d ON d.photo_id = p.id";

fn where_sql(clauses: &[String]) -> String {
    if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    }
}

fn query_page(conn: &Connection, query: &PhotoQuery) -> Result<PhotoPage, CatalogError> {
    let sort = query.sort.unwrap_or_default();
    let (mut clauses, mut values) = filters(conn, query)?;

    let total: i64 = conn
        .query_row(
            &format!("SELECT count(*) {FROM} {}", where_sql(&clauses)),
            params_from_iter(values.iter()),
            |r| r.get(0),
        )
        .map_err(storage)?;

    if let Some(cursor) = &query.cursor {
        let cursor =
            Cursor::decode(cursor).ok_or_else(|| CatalogError::Storage("invalid cursor".into()))?;
        let (clause, vals) = cursor.after(sort)?;
        clauses.push(clause);
        values.extend(vals);
    }
    let limit = query.page_size();
    values.push(Value::Integer(i64::from(limit) + 1));

    // The page's photos are chosen first from the sort keys alone; the
    // details (several lookups per photo) are read for those rows only.
    let page = format!(
        "SELECT p.id, {QUALITY_SQL} AS quality {FROM} {} ORDER BY {} LIMIT ?",
        where_sql(&clauses),
        order_by(sort)
    );
    let sql = format!(
        "SELECT p.id, p.captured_local, p.camera_make, p.camera_model, p.lens, p.place_city, p.place_country,
                coalesce(d.flag, 'unflagged'), coalesce(d.rating, 0), p.width, p.height, p.orientation,
                EXISTS (SELECT 1 FROM asset a WHERE a.photo_id = p.id AND a.role = 'raw'),
                (SELECT a.path FROM asset a WHERE a.photo_id = p.id AND a.role <> 'sidecar'
                 ORDER BY a.role = 'raw' LIMIT 1),
                sm.series_id, sm.best IS NOT NULL,
                (SELECT count(*) FROM series_member x WHERE x.series_id = sm.series_id),
                {QUALITY_SQL} AS quality,
                coalesce(pss.keeper, 0),
                EXISTS (SELECT 1 FROM asset a WHERE a.photo_id = p.id AND a.role = 'image')
         FROM ({page}) pg JOIN photo p ON p.id = pg.id
                LEFT JOIN decision d ON d.photo_id = p.id
                LEFT JOIN series_member sm ON sm.photo_id = p.id
                LEFT JOIN photo_score pss ON pss.photo_id = p.id
         ORDER BY {}",
        order_by(sort)
    );
    let mut stmt = conn.prepare_cached(&sql).map_err(storage)?;
    let mut photos = stmt
        .query_map(params_from_iter(values.iter()), |row| {
            let local: Option<String> = row.get(1)?;
            let make: Option<String> = row.get(2)?;
            let model: Option<String> = row.get(3)?;
            let flag: String = row.get(7)?;
            let (w, h): (Option<u32>, Option<u32>) = (row.get(9)?, row.get(10)?);
            let orientation = Orientation::from_exif(row.get(11)?);
            let (width, height) = if orientation.swaps_dimensions() {
                (h, w)
            } else {
                (w, h)
            };
            let path: String = row.get::<_, Option<String>>(13)?.unwrap_or_default();
            let quality: Option<f64> = row.get(17)?;
            let summary = PhotoSummary {
                id: row.get(0)?,
                day: local.as_ref().map(|l| l[..10.min(l.len())].to_owned()),
                captured_at: local,
                camera: (make.is_some() || model.is_some()).then(|| {
                    Camera::new(make.unwrap_or_default(), model.unwrap_or_default()).display_name()
                }),
                lens: row.get(4)?,
                city: row.get(5)?,
                country: row.get(6)?,
                flag: Flag::from_name(&flag).unwrap_or_default(),
                rating: row.get(8)?,
                width,
                height,
                has_raw: row.get(12)?,
                has_image: row.get(19)?,
                file_name: path.rsplit('/').next().unwrap_or_default().to_owned(),
                series_id: row.get(14)?,
                best_in_series: row.get::<_, Option<bool>>(15)?.unwrap_or(false),
                series_size: row.get::<_, u32>(16)?,
                quality: quality.map(|q| q as f32),
                keeper: row.get(18)?,
            };
            // The exact stored score, for the cursor.
            Ok((summary, quality))
        })
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?;

    let next_cursor = if photos.len() > limit as usize {
        photos.truncate(limit as usize);
        let (last, last_quality) = photos.last().cloned().expect("non-empty page");
        Some(
            match (sort, &last.captured_at) {
                (PhotoSort::ImportedDesc, _) => Cursor::Imported { id: last.id },
                (PhotoSort::QualityDesc, _) => Cursor::Scored {
                    score: last_quality,
                    id: last.id,
                },
                (_, Some(local)) => Cursor::Dated {
                    local: local.clone(),
                    id: last.id,
                },
                (_, None) => Cursor::Undated { id: last.id },
            }
            .encode(),
        )
    } else {
        None
    };
    Ok(PhotoPage {
        photos: photos.into_iter().map(|(p, _)| p).collect(),
        next_cursor,
        total: total as usize,
    })
}

fn counted<T>(
    conn: &Connection,
    sql: &str,
    map: impl Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<Counted<T>>, CatalogError>
where
    T: ts_rs::TS,
{
    let mut stmt = conn.prepare(sql).map_err(storage)?;
    stmt.query_map([], |row| {
        Ok(Counted {
            value: map(row)?,
            count: row.get::<_, i64>("n")? as usize,
        })
    })
    .map_err(storage)?
    .collect::<Result<Vec<_>, _>>()
    .map_err(storage)
}

/// One entry per camera name: spellings that display the same are counted
/// together under the most used one (the camera filter matches all of
/// them). `cameras` come most used first.
fn merge_spellings(cameras: Vec<Counted<CameraFacet>>) -> Vec<Counted<CameraFacet>> {
    let mut merged: Vec<Counted<CameraFacet>> = Vec::new();
    for c in cameras {
        match merged.iter_mut().find(|m| m.value.label == c.value.label) {
            Some(m) => m.count += c.count,
            None => merged.push(c),
        }
    }
    merged.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.value.label.cmp(&b.value.label))
    });
    merged
}

fn facets(conn: &Connection, filter: Option<&PhotoQuery>) -> Result<PhotoFacets, CatalogError> {
    let (clauses, values) = match filter {
        Some(f) => filters(conn, f)?,
        None => Default::default(),
    };
    let (total, first, last): (i64, Option<String>, Option<String>) = conn
        .query_row(
            &format!(
                "SELECT count(*), substr(min(p.captured_local), 1, 10), substr(max(p.captured_local), 1, 10)
                 {FROM} {}",
                where_sql(&clauses)
            ),
            params_from_iter(values.iter()),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(storage)?;
    let mut day_clauses = clauses.clone();
    day_clauses.push("p.captured_local IS NOT NULL".into());
    let mut stmt = conn
        .prepare(&format!(
            "SELECT substr(p.captured_local, 1, 10) AS day, count(*) AS n {FROM} {} GROUP BY day ORDER BY day DESC",
            where_sql(&day_clauses)
        ))
        .map_err(storage)?;
    let days = stmt
        .query_map(params_from_iter(values.iter()), |r| {
            Ok(Counted {
                value: r.get::<_, String>("day")?,
                count: r.get::<_, i64>("n")? as usize,
            })
        })
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)?;
    let cameras = counted(
        conn,
        "SELECT coalesce(camera_make, '') AS make, coalesce(camera_model, '') AS model, count(*) AS n FROM photo
         WHERE camera_make IS NOT NULL OR camera_model IS NOT NULL GROUP BY make, model ORDER BY n DESC, make, model",
        |r| {
            let key = CameraKey { make: r.get("make")?, model: r.get("model")? };
            let label = Camera::new(&key.make, &key.model).display_name();
            Ok(CameraFacet { key, label })
        },
    )?;
    let cameras = merge_spellings(cameras);
    let lenses = counted(
        conn,
        "SELECT lens, count(*) AS n FROM photo WHERE lens IS NOT NULL GROUP BY lens ORDER BY n DESC, lens",
        |r| r.get("lens"),
    )?;
    let places = counted(
        conn,
        "SELECT place_city, place_country, place_country_code, count(*) AS n FROM photo
         WHERE place_city IS NOT NULL GROUP BY place_country_code, place_city ORDER BY n DESC, place_city",
        |r| Ok(PlaceFacet { city: r.get(0)?, country: r.get(1)?, country_code: r.get::<_, Option<String>>(2)?.unwrap_or_default() }),
    )?;
    let mut flags = Vec::new();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT coalesce(d.flag, 'unflagged') AS f, count(*) {FROM} GROUP BY f ORDER BY f"
        ))
        .map_err(storage)?;
    for row in stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        .map_err(storage)?
    {
        let (f, n) = row.map_err(storage)?;
        if let Some(flag) = Flag::from_name(&f) {
            flags.push(FlagCount {
                flag,
                count: n as usize,
            });
        }
    }
    let auto_picked: i64 = conn
        .query_row(
            &format!("SELECT count(*) {FROM} WHERE {AUTO_PICKED_SQL}"),
            [],
            |r| r.get(0),
        )
        .map_err(storage)?;
    let mut ratings = vec![0usize; 6];
    let mut stmt = conn
        .prepare(&format!(
            "SELECT coalesce(d.rating, 0) AS r, count(*) {FROM} GROUP BY r"
        ))
        .map_err(storage)?;
    for row in stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(storage)?
    {
        let (r, n) = row.map_err(storage)?;
        if let Some(slot) = ratings.get_mut(r as usize) {
            *slot = n as usize;
        }
    }
    Ok(PhotoFacets {
        total: total as usize,
        first_day: first,
        last_day: last,
        days,
        cameras,
        lenses,
        places,
        flags,
        auto_picked: auto_picked as usize,
        ratings,
    })
}

impl SqliteCatalog {
    pub(super) fn query_photos(&self, query: &PhotoQuery) -> Result<PhotoPage, CatalogError> {
        query_page(&self.conn(), query)
    }

    pub(super) fn photo_facets(
        &self,
        filter: Option<&PhotoQuery>,
    ) -> Result<PhotoFacets, CatalogError> {
        facets(&self.conn(), filter)
    }

    pub(super) fn load_decision(&self, id: PhotoId) -> Result<Decision, CatalogError> {
        let row: Option<(String, u8)> = self
            .conn()
            .query_row(
                "SELECT flag, rating FROM decision WHERE photo_id = ?1",
                [id.0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(storage)?;
        Ok(row
            .map(|(flag, rating)| Decision {
                flag: Flag::from_name(&flag).unwrap_or_default(),
                rating: Rating::new(rating).unwrap_or_default(),
            })
            .unwrap_or_default())
    }

    pub(super) fn store_decision(
        &self,
        id: PhotoId,
        decision: Decision,
    ) -> Result<(), CatalogError> {
        self.conn()
            .execute(
                "INSERT INTO decision (photo_id, flag, rating) VALUES (?1, ?2, ?3)
                 ON CONFLICT (photo_id) DO UPDATE SET flag = excluded.flag, rating = excluded.rating,
                     revision = revision + 1,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
                params![id.0, decision.flag.as_str(), decision.rating.stars()],
            )
            .map_err(|e| match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::ConstraintViolation) => CatalogError::Storage(format!("no photo {}", id.0)),
                _ => storage(e),
            })?;
        Ok(())
    }
}

impl SqliteCatalog {
    pub(super) fn load_dirty(
        &self,
    ) -> Result<Vec<picturesque_app::ports::catalog::DirtyDecision>, CatalogError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT photo_id, flag, rating, revision, auto_label FROM decision
                 WHERE sidecar_revision IS NULL OR sidecar_revision <> revision ORDER BY photo_id",
            )
            .map_err(storage)?;
        stmt.query_map([], |r| {
            let flag: String = r.get(1)?;
            Ok(picturesque_app::ports::catalog::DirtyDecision {
                id: PhotoId(r.get(0)?),
                decision: Decision {
                    flag: Flag::from_name(&flag).unwrap_or_default(),
                    rating: Rating::new(r.get(2)?).unwrap_or_default(),
                },
                token: r.get::<_, i64>(3)?.to_string(),
                auto_labeled: r.get(4)?,
            })
        })
        .map_err(storage)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage)
    }

    pub(super) fn load_auto_labeled(&self) -> Result<HashSet<PhotoId>, CatalogError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT photo_id FROM decision WHERE auto_label = 1")
            .map_err(storage)?;
        stmt.query_map([], |r| Ok(PhotoId(r.get(0)?)))
            .map_err(storage)?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(storage)
    }

    pub(super) fn store_auto_labeled(&self, ids: &[PhotoId]) -> Result<usize, CatalogError> {
        let json = serde_json::to_string(&ids.iter().map(|id| id.0).collect::<Vec<_>>())
            .map_err(storage)?;
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(storage)?;
        tx.execute(
            "INSERT INTO decision (photo_id)
             SELECT p.id FROM photo p JOIN json_each(?1) j ON j.value = p.id
             WHERE true
             ON CONFLICT (photo_id) DO NOTHING",
            [&json],
        )
        .map_err(storage)?;
        let changed = tx
            .execute(
                "UPDATE decision
                 SET auto_label = 1 - auto_label, revision = revision + 1
                 WHERE auto_label <> (photo_id IN (SELECT value FROM json_each(?1)))",
                [&json],
            )
            .map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(changed)
    }

    pub(super) fn mark_written(&self, id: PhotoId, token: &str) -> Result<(), CatalogError> {
        let revision: i64 = token
            .parse()
            .map_err(|_| CatalogError::Storage(format!("bad sidecar token {token}")))?;
        self.conn()
            .execute(
                "UPDATE decision SET sidecar_revision = ?2, sidecar_written_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE photo_id = ?1 AND revision = ?2",
                params![id.0, revision],
            )
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn realias_renames_whole_aliases_only() {
        assert_eq!(
            realias(AUTO_PICKED_SQL, "p", "p2"),
            AUTO_PICKED_SQL.replace("ap.photo_id = p.id", "ap.photo_id = p2.id")
        );
        assert_eq!(
            realias("p.id = d.photo_id", "d", "d2"),
            "p.id = d2.photo_id"
        );
        assert_eq!(realias("(p.x) AND tmp.y", "p", "q"), "(q.x) AND tmp.y");
    }

    #[test]
    fn cursors_round_trip() {
        for c in [
            Cursor::Dated {
                local: "2026-10-12T14:30:05.25".into(),
                id: 7,
            },
            Cursor::Undated { id: 3 },
            Cursor::Imported { id: 9 },
            Cursor::Scored {
                score: Some(0.123_456_789_012_345_67),
                id: 4,
            },
            Cursor::Scored { score: None, id: 5 },
        ] {
            assert_eq!(Cursor::decode(&c.encode()), Some(c));
        }
        assert_eq!(Cursor::decode("x|1"), None);
        assert_eq!(Cursor::decode("d|2026|nope"), None);
        assert_eq!(Cursor::decode("s|NaN|1"), None);
    }
}
