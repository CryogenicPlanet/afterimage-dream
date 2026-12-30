//! Give the Architect a few working joints for the requested motion. Never
//! bind an asset name to a prefabricated model or change an explicit route.
use super::{Guide, Route, Spec, Travel};
use anyhow::{Result, ensure};
use glam::Vec3;

fn shuttle(request: &str) -> bool {
    [
        "back and forth",
        "to and fro",
        "up and down the aisle",
        "shuttle along",
        "backwards and forwards",
    ]
    .iter()
    .any(|w| request.contains(w))
}
fn gears(request: &str) -> bool {
    request
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "cogs" | "gears" | "gear" | "cog"))
}
fn opposed(request: &str) -> bool {
    gears(request)
        && [
            "opposite directions",
            "counter-rotat",
            "counterrotat",
            "counter rotat",
            "opposing directions",
        ]
        .iter()
        .any(|w| request.contains(w))
}
pub(crate) fn guide(words: &str) -> String {
    let s = words.to_lowercase();
    let mut hint = String::new();
    if shuttle(&s) && s.contains("aisle") {
        hint.push_str(r#" Use animate(name,parts,"aisle",{speed:.55,lift:3.3,travel:"shuttle",solid:false,face:false}). The literal string "aisle" selects a clear route. A single point stays still. Use the same local origin [0,0,0] for the core and attachments."#);
    }
    if gears(&s) {
        hint.push_str(r#" For exposed gears put gears("gold",[-.46,0,.76],[.11,-.15,.76],{teeth:[18,12],spin:28}) in parts once, use the SAME Z for both centers, .05 in front of the foremost face (+Z). Keep clear of glass and other covers. A thin spindle reaches back to the body. It returns two working joints."#);
    }
    if s.contains("spiral") || s.contains("coiled") {
        hint.push_str(r#" For the main body itself use volute("opal",[0,0,0],1,{turns:2,end:-55,ribs:14,flare:.4,coat:"prism",trim:"gold"}) for a ribbed spiral. Reach from this spiral's broad end to any face or tail, do not fill in the coil with a lathe."#);
    }
    if [
        "pear-shaped",
        "waist",
        "soundbox",
        "shield",
        "neck",
        "strings",
        "soundboard",
        "soundhole",
        "outline",
        "inlaid",
        "plucked",
    ]
    .iter()
    .any(|w| s.contains(w))
    {
        hint.push_str(r#" For a shaped outline with thickness and relief use shell(finish,rows,{depth:.24,binding:"brass"}). Sketch half-width versus rising Y. Shape a bold contour. Use its +Z face (centre z=depth/2) for visible detail. Keep a long neck upright above it, touching the tapered end. For taut strings use lace on the FRONT with the bridge just above that surface, attached to the same face as the fingerboard. Set contrasting features like a dark sound hole in gilt rings just below the strings (hoop angles [90,0,0])."#);
    }
    if s.contains("wings") || s.contains("fins") || s.contains("feathers") {
        hint.push_str(r#" Make paired articulated vanes. Example hinges([[-.48,0,0],[.48,0,0]],p=>vane(["prism#244B91","gold"],p,[p[0]*3,.6,.14],.46,{twist:25,bow:.14}),{axis:[0,1,0],swing:32,frequency:.4,stagger:180}). A fan needs several distinct blades on each side."#);
    }
    if !hint.is_empty() {
        hint.push_str(" Fit the dimensions and materials to the subject. Include a striking silhouette, anatomy or moving mechanism, surface detailing and highlights.")
    }
    hint
}

/// The one-point shorthand erases speed, adding a 2 cm stub to orient a
/// stationary model. Recover movement only for an explicit aisle shuttle.
pub(super) fn fit_shuttle(s: &mut Spec, request: &str) -> bool {
    if s.mount.is_some()
        || !shuttle(request)
        || s.travel == Travel::Loop
        || s.speed != 0.
        || s.lift <= 1.8
    {
        return false;
    }
    let Route::Points(points) = &s.route else {
        return false;
    };
    let [a, b] = points.as_slice() else {
        return false;
    };
    if a[0] != b[0] || a[1] != b[1] || ((b[2] - a[2]) - 0.02).abs() > 0.0001 {
        return false;
    }
    s.lift = s.lift.max(a[1]);
    s.pinned = false;
    s.route = Route::Guide(Guide::Aisle);
    s.speed = if request.contains("slow") { 0.45 } else { 1.25 };
    s.travel = Travel::Shuttle;
    true
}

/// Check only concrete promises about newly added motion. A bad first
/// attempt gets the same repair opportunities as a malformed recipe.
pub(crate) fn validate_motion(before: &[Spec], after: &[Spec], request: &str) -> Result<()> {
    let added: Vec<_> = after
        .iter()
        .filter(|s| !before.iter().any(|b| s.name.eq_ignore_ascii_case(&b.name)))
        .collect();
    if added.is_empty() {
        return Ok(());
    }
    if shuttle(request) && request.contains("aisle") {
        ensure!(
            added.iter().any(|s| s.travel == Travel::Shuttle
                && s.speed != 0.
                && match &s.route {
                    Route::Guide(Guide::Aisle) => true,
                    Route::Points(points) => points
                        .windows(2)
                        .any(|p| Vec3::from(p[0]).distance(Vec3::from(p[1])) > 0.1),
                    _ => false,
                }),
            "The request needs a moving return trip. Use route 'aisle', speed .55 and travel:'shuttle' on animate()."
        );
    }
    if opposed(request) {
        let mut spins = added
            .iter()
            .flat_map(|s| &s.joints)
            .filter(|j| j.spin != 0.)
            .map(|j| Vec3::from(j.axis).normalize() * j.spin.signum());
        let mut pair = false;
        while let Some(axis) = spins.next() {
            if spins.clone().any(|other| axis.dot(other) < -0.97) {
                pair = true;
                break;
            }
        }
        ensure!(
            pair,
            "The gears need opposing rotations. Insert gears('gold',[-.3,0,.55],[.22,0,.55],{{spin:30}}) into the moving assembly, adjusting both attachment points."
        );
    }
    Ok(())
}
