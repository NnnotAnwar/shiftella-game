//! Validation and required i18n keys of package C's content (`build_wishes.ron`,
//! `corners.ron`, `attic.ron`). Child of `validate`, so it reuses the core reference index.

use std::collections::HashSet;

use super::{Index, check_placeholders, duplicates};
use crate::content::build::{ATTIC_FLAG, RestoreDef, WishWho};
use crate::content::handson::logic::{XRef, visit_conds, visit_fx};
use crate::content::handson::{Cond, Fx};
use crate::content::{BuildCategory, Content};
use crate::i18n::{I18n, Lang};

fn xrefs(
    c: &Content,
    i18n: &I18n,
    ix: &Index<'_>,
    refs: Vec<XRef<'_>>,
    ctx: &str,
    out: &mut Vec<String>,
) {
    let h = &c.handson;
    for r in refs {
        let ok = match r {
            XRef::Core(core) => {
                ix.check(core, i18n, ctx, out);
                continue;
            }
            XRef::Recipe(x) => h.recipe(x).is_some(),
            XRef::Ingredient(x) => h.ingredient(x).is_some(),
            XRef::Moment(x) => h.moment(x).is_some(),
            XRef::Record(x) => h.record(x).is_some(),
            XRef::Theme(x) => h.theme(x).is_some(),
            XRef::SeasonPhase(x) => h.phase(x).is_some(),
            XRef::Napkin(x) => h.extras.napkins.iter().any(|n| n.id == x),
            XRef::Restore(x) => c.build.restore_project(x).is_some(),
            XRef::Latte(_) | XRef::MusicTrack(_) => true,
        };
        if !ok {
            out.push(format!("{ctx}: unknown reference {r:?}"));
        }
    }
}

fn conds(
    c: &Content,
    i18n: &I18n,
    ix: &Index<'_>,
    list: &[Cond],
    ctx: &str,
    out: &mut Vec<String>,
) {
    let mut refs = Vec::new();
    visit_conds(list, &mut |r| refs.push(r));
    xrefs(c, i18n, ix, refs, ctx, out);
}

fn fx(c: &Content, i18n: &I18n, ix: &Index<'_>, list: &[Fx], ctx: &str, out: &mut Vec<String>) {
    let mut refs = Vec::new();
    visit_fx(list, &mut |r| refs.push(r));
    xrefs(c, i18n, ix, refs, ctx, out);
}

pub(super) fn validate(c: &Content, i18n: &I18n, ix: &Index<'_>, out: &mut Vec<String>) {
    let b = &c.build;
    duplicates(
        "build wishes",
        b.wishes.wishes.iter().map(|w| w.id.as_str()),
        out,
    );
    duplicates(
        "corners",
        b.corners.corners.iter().map(|w| w.id.as_str()),
        out,
    );
    duplicates("attic", b.attic.pieces.iter().map(|w| w.id.as_str()), out);
    validate_restore(c, ix, out);
    validate_decor(c, i18n, ix, out);
    if !ix.flags.contains(ATTIC_FLAG) {
        out.push(format!(
            "story.ron: flag `{ATTIC_FLAG}` (attic pieces) is not declared"
        ));
    }

    // --- requests ---------------------------------------------------------------------------
    for w in &b.wishes.wishes {
        let ctx = format!("build_wishes.ron `{}`", w.id);
        match &w.who {
            WishWho::Regular(r) => {
                if !ix.regulars.contains_key(r.as_str()) {
                    out.push(format!("{ctx}: unknown regular `{r}`"));
                }
            }
            WishWho::Staff(Some(s)) => {
                if !ix.staff.contains(s.as_str()) {
                    out.push(format!("{ctx}: unknown staff archetype `{s}`"));
                }
            }
            WishWho::Staff(None) => {}
            WishWho::Guests(g) => {
                if !ix.guests.contains(g.as_str()) {
                    out.push(format!("{ctx}: unknown guest archetype `{g}`"));
                }
            }
        }
        if w.def.is_none() && w.tag.is_none() {
            out.push(format!(
                "{ctx}: needs a `def` or a `tag` (the build card badge)"
            ));
        }
        if let Some(d) = &w.def
            && !ix.furniture.contains(d.as_str())
        {
            out.push(format!("{ctx}: unknown furniture `{d}`"));
        }
        if let Some(t) = &w.tag
            && !ix.tags.contains(t.as_str())
        {
            out.push(format!("{ctx}: unknown furniture tag `{t}`"));
        }
        if w.done.is_empty() {
            out.push(format!(
                "{ctx}: `done` is empty (it would be fulfilled at once)"
            ));
        }
        conds(c, i18n, ix, &w.appear, &ctx, out);
        conds(c, i18n, ix, &w.done, &ctx, out);
        fx(c, i18n, ix, &w.reward, &ctx, out);
    }

    // --- corners ----------------------------------------------------------------------------
    for k in &b.corners.corners {
        let ctx = format!("corners.ron `{}`", k.id);
        if k.needs.is_empty() {
            out.push(format!("{ctx}: no needs"));
        }
        if k.needs.first().is_some_and(|n| n.count != 1) {
            out.push(format!("{ctx}: the first need is the anchor (count 1)"));
        }
        for n in &k.needs {
            if n.defs.is_empty() && n.tags.is_empty() {
                out.push(format!("{ctx}: a need without defs or tags"));
            }
            if n.count == 0 {
                out.push(format!("{ctx}: a need with count 0"));
            }
            for d in &n.defs {
                if !ix.furniture.contains(d.as_str()) {
                    out.push(format!("{ctx}: unknown furniture `{d}`"));
                }
            }
            for t in &n.tags {
                if !ix.tags.contains(t.as_str()) {
                    out.push(format!("{ctx}: unknown furniture tag `{t}`"));
                }
            }
        }
        for a in &k.attracts {
            if !ix.guests.contains(a.as_str()) {
                out.push(format!("{ctx}: unknown guest archetype `{a}`"));
            }
        }
        if !(0.0..=10.0).contains(&k.bonus) {
            out.push(format!("{ctx}: bonus {} out of 0–10", k.bonus));
        }
        if !(1.0..=2.0).contains(&k.attract_mul) {
            out.push(format!("{ctx}: attract_mul {} out of 1–2", k.attract_mul));
        }
        if k.radius == 0 || k.radius > 4 {
            out.push(format!("{ctx}: radius {} out of 1–4", k.radius));
        }
    }
    if b.corners.max_bonus <= 0.0 {
        out.push("corners.ron: max_bonus must be > 0".into());
    }
    for (key, ph) in crate::content::build::UI_KEYS {
        let declared: Vec<String> = ph.iter().map(|s| s.to_string()).collect();
        check_placeholders(i18n, key, &declared, out);
    }

    // --- attic -----------------------------------------------------------------------------
    let a = &b.attic;
    if a.per_week == 0 {
        out.push("attic.ron: per_week must be > 0".into());
    }
    let mut seen = HashSet::new();
    for p in &a.pieces {
        let ctx = format!("attic.ron `{}`", p.id);
        seen.insert(p.id.as_str());
        let Some(d) = c.furniture_def(&p.id) else {
            out.push(format!("{ctx}: no furniture `{}` in furniture.ron", p.id));
            continue;
        };
        if d.unlock_flag.as_deref() != Some(ATTIC_FLAG) {
            out.push(format!(
                "{ctx}: the furniture must be hidden with `unlock_flag: \"{ATTIC_FLAG}\"`"
            ));
        }
        if !d.unique {
            out.push(format!("{ctx}: attic pieces are unique"));
        }
        if matches!(d.category, BuildCategory::Floors | BuildCategory::Structure) {
            out.push(format!(
                "{ctx}: floors / structure can't come from the attic"
            ));
        }
        if p.price == 0 || p.price >= d.price {
            out.push(format!(
                "{ctx}: second-hand price {} must be below the new price {}",
                p.price, d.price
            ));
        }
    }
    for f in &c.furniture {
        if f.unlock_flag.as_deref() == Some(ATTIC_FLAG) && !seen.contains(f.id.as_str()) {
            out.push(format!(
                "furniture.ron `{}`: hidden as an attic piece but not in attic.ron",
                f.id
            ));
        }
    }
    let br = &a.back_room;
    if br.price == 0 {
        out.push("attic.ron back_room: price must be > 0".into());
    }
    for (id, _, _, _) in &br.pieces {
        if !ix.furniture.contains(id.as_str()) {
            out.push(format!("attic.ron back_room: unknown furniture `{id}`"));
        }
    }
}

/// «Lida's café, restored» (`restore.ron`).
fn validate_restore(c: &Content, ix: &Index<'_>, out: &mut Vec<String>) {
    let r = &c.build.restore;
    duplicates("restore", r.projects.iter().map(|p| p.id.as_str()), out);
    if r.projects.is_empty() {
        return;
    }
    if r.max_bonus <= 0.0 {
        out.push("restore.ron: max_bonus must be > 0".into());
    }
    if r.fallback_at.minutes_since_open() < 0 {
        out.push("restore.ron: fallback_at must be within the night".into());
    }
    let mut looks = Vec::new();
    for (own, p) in r.projects.iter().enumerate() {
        let ctx = format!("restore.ron `{}`", p.id);
        if p.price == 0 {
            out.push(format!("{ctx}: price must be > 0"));
        }
        if !(1..=2).contains(&p.days) {
            out.push(format!("{ctx}: days {} out of 1–2", p.days));
        }
        if !(0.0..=4.0).contains(&p.coziness) {
            out.push(format!("{ctx}: coziness {} out of 0–4", p.coziness));
        }
        if !ix.regulars.contains_key(p.who.as_str()) {
            out.push(format!("{ctx}: unknown regular `{}`", p.who));
        }
        if let Some(n) = &p.needs
            && c.furniture_def(n).is_none()
        {
            out.push(format!("{ctx}: unknown furniture `{n}`"));
        }
        if looks.contains(&p.look) {
            out.push(format!("{ctx}: look {:?} used twice", p.look));
        }
        looks.push(p.look);
        // a stage comes after an earlier project of its own kind (the café's or the town's)
        if let Some(a) = &p.after {
            match r.projects.iter().position(|q| &q.id == a) {
                None => out.push(format!("{ctx}: after unknown project `{a}`")),
                Some(i) if i >= own => {
                    out.push(format!("{ctx}: after `{a}` must be listed before it"))
                }
                Some(i) if r.projects[i].town != p.town => {
                    out.push(format!("{ctx}: after `{a}`, a project of the other list"))
                }
                Some(i) if r.projects[i].from_night > p.from_night => {
                    out.push(format!("{ctx}: offered before `{a}` is"))
                }
                _ => {}
            }
        }
    }
    // the town's gift is one chain: every stage but the first follows the one before it
    let town: Vec<&RestoreDef> = r.projects.iter().filter(|p| p.town).collect();
    for (i, p) in town.iter().enumerate() {
        let want = i.checked_sub(1).map(|j| town[j].id.as_str());
        if p.after.as_deref() != want {
            out.push(format!(
                "restore.ron `{}`: a town stage must follow the previous one ({want:?})",
                p.id
            ));
        }
    }
}

/// A condition list that reads the coziness meter (`CozinessAtLeast`, also inside `All` /
/// `Any` / `Not`).
fn uses_coziness(list: &[Cond]) -> bool {
    use crate::content::handson::XCondition as X;
    list.iter().any(|c| match c {
        Cond::X(X::CozinessAtLeast(_)) => true,
        Cond::X(X::All(l) | X::Any(l)) => uses_coziness(l),
        Cond::X(X::Not(b)) => uses_coziness(std::slice::from_ref(b.as_ref())),
        _ => false,
    })
}

/// Decor perks and extra unlock conditions on `furniture.ron` (0.3.11, `sim::decor`).
fn validate_decor(c: &Content, i18n: &I18n, ix: &Index<'_>, out: &mut Vec<String>) {
    use crate::content::build::DecorPerk;
    let arch = |a: &[String], ctx: &str, out: &mut Vec<String>| {
        for g in a {
            if !ix.guests.contains(g.as_str()) {
                out.push(format!("{ctx}: unknown guest archetype `{g}`"));
            }
        }
    };
    for f in &c.furniture {
        let ctx = format!("furniture.ron `{}`", f.id);
        conds(c, i18n, ix, &f.unlock_when, &ctx, out);
        // the coziness itself depends on what stands in the café (a loop)
        if uses_coziness(&f.unlock_when) {
            out.push(format!("{ctx}: unlock_when can't depend on the coziness"));
        }
        if !f.perks.is_empty() && f.category == BuildCategory::Structure {
            out.push(format!("{ctx}: structure can't have perks"));
        }
        for p in &f.perks {
            let key = p.tip_key();
            if !Lang::ALL.iter().all(|l| i18n.get(*l, &key).is_some()) {
                out.push(format!("{ctx}: missing tooltip `{key}` in some language"));
            }
            match p {
                DecorPerk::Cozy { add, when, .. } => {
                    if !(0.0..=3.0).contains(add) || *add == 0.0 {
                        out.push(format!("{ctx}: Cozy add {add} out of (0, 3]"));
                    }
                    if uses_coziness(when) {
                        out.push(format!("{ctx}: a Cozy perk can't depend on the coziness"));
                    }
                    conds(c, i18n, ix, when, &ctx, out);
                }
                DecorPerk::Patience {
                    mul, archetypes, ..
                } => {
                    if !(1.0..=1.25).contains(mul) || *mul == 1.0 {
                        out.push(format!("{ctx}: Patience mul {mul} out of (1, 1.25]"));
                    }
                    arch(archetypes, &ctx, out);
                }
                DecorPerk::Satisfaction {
                    add, archetypes, ..
                } => {
                    if !(0.0..=4.0).contains(add) || *add == 0.0 {
                        out.push(format!("{ctx}: Satisfaction add {add} out of (0, 4]"));
                    }
                    arch(archetypes, &ctx, out);
                }
                DecorPerk::CatBed { .. } => {}
                DecorPerk::Moment { id, .. } => {
                    if c.handson.moment(id).is_none() {
                        out.push(format!("{ctx}: unknown moment `{id}`"));
                    }
                }
            }
        }
    }
}

pub(super) fn required_keys(c: &Content) -> Vec<String> {
    let b = &c.build;
    let mut keys = Vec::new();
    for w in &b.wishes.wishes {
        keys.extend([w.reason_key(), w.ask_key(), w.thanks_key()]);
    }
    for k in &b.corners.corners {
        keys.extend([k.name_key(), k.desc_key(), format!("corner.{}.what", k.id)]);
    }
    for p in &b.attic.pieces {
        keys.push(p.story_key());
    }
    for p in &b.restore.projects {
        keys.extend([p.name_key(), p.desc_key(), p.line_key(), p.own_key()]);
    }
    // decor pieces with an extra unlock say how on their locked card
    for f in c.furniture.iter().filter(|f| !f.unlock_when.is_empty()) {
        keys.push(f.lock_key());
    }
    keys.extend(
        crate::content::build::UI_KEYS
            .iter()
            .map(|k| k.0.to_string()),
    );
    keys
}
