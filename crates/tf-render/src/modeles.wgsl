// La passe de MODÈLES : une instance par FACE, une pose par bloc.
//
// La géométrie vit une seule fois par état, dans `faces`. Un bloc posé ne
// porte que seize octets. Le sommet recolle les deux.
//
// Chaque pose a un nombre de faces différent — six pour une dalle, jusqu'à 492
// pour le pire bloc du serveur — donc « n faces par instance » n'existe pas. La
// pose porte le RANG de sa première face dans le flot global, et le sommet
// retrouve sa pose par dichotomie : un seul appel de dessin, zéro octet par
// face.

struct Camera {
    vue_projection: mat4x4<f32>,
    // L'œil en coordonnées HOMOGÈNES : w = 1 pour une perspective (un point),
    // w = 0 pour une projection orthogonale (la direction VERS l'observateur).
    oeil: vec4<f32>,
    // La COUPE : xyz sa normale, w sa distance ; tout à zéro sans coupe.
    coupe: vec4<f32>,
};

// **Un `vec3<f32>` s'aligne sur seize octets en WGSL.** Les bornes sont donc
// des `vec4` des deux côtés : la correspondance avec la structure Rust se LIT,
// au lieu de reposer sur des règles de bourrage. Un test compare les tailles.
struct FaceModele {
    min: vec4<f32>,
    max: vec4<f32>,
    uv: vec4<f32>,
    face: u32,
    couche: u32,
    teinte: u32,
    cullable: u32,
};

struct Pose {
    // x | y << 8 | z << 16 | voisins_opaques << 24
    local: u32,
    section: u32,
    debut_face: u32,
    debut_modele: u32,
};

struct Origine {
    position: vec4<f32>,
};

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var echantillonneur: sampler;
// La table des origines est PARTAGÉE avec la passe gloutonne : deux tables se
// décaleraient le jour où l'une saute une section vide.
@group(1) @binding(0) var<storage, read> origines: array<Origine>;
@group(2) @binding(0) var<storage, read> faces: array<FaceModele>;
// Liée à sa taille EXACTE, pas à celle du tampon : `pose_de` dichotomise
// jusqu'à `arrayLength(&poses)`, et un tampon qui a grandi d'avance porterait
// au-delà des poses périmées que la recherche prendrait pour des vraies.
@group(2) @binding(1) var<storage, read> poses: array<Pose>;

struct Sortie {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) couche: u32,
    @location(2) ombre: f32,
    @location(3) teinte: vec3<f32>,
    // Pour la coupe : la position, et la direction de la face, bit 3 levé
    // quand son cuboïde est PLAT sur cet axe (voir `fs`).
    @location(4) monde: vec3<f32>,
    @location(5) @interpolate(flat) face: u32,
};

// Le même ombrage que la passe gloutonne, et pour la même raison : la face
// NÉGATIVE d'abord. Deux tables divergeraient, et un escalier sortirait éclairé
// à l'envers de la marche qu'il touche.
fn ombre_de(face: u32) -> f32 {
    switch face {
        case 0u, 1u: { return 0.6; }
        case 2u:     { return 0.5; }
        case 3u:     { return 1.0; }
        default:     { return 0.8; }
    }
}

/// La pose dont la face globale `f` fait partie.
///
/// `poses[p].debut_face` est croissant : on cherche le dernier rang dont le
/// début est ≤ f. Vingt itérations sur un million de poses.
fn pose_de(f: u32) -> u32 {
    var lo = 0u;
    var hi = arrayLength(&poses);
    loop {
        if (lo + 1u >= hi) { break; }
        let mid = lo + (hi - lo) / 2u;
        if (poses[mid].debut_face <= f) { lo = mid; } else { hi = mid; }
    }
    return lo;
}

fn decompresse(t: u32) -> vec3<f32> {
    return vec3<f32>(
        f32((t >> 0u) & 255u) / 255.0,
        f32((t >> 8u) & 255u) / 255.0,
        f32((t >> 16u) & 255u) / 255.0,
    );
}

@vertex
fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) inst: u32) -> Sortie {
    let p = poses[pose_de(inst)];

    var out: Sortie;
    // **Une pose VIDE** — un trou, ou le terminal d'une place — ne dessine
    // rien, et surtout ne LIT rien : elle n'a pas de modèle, et `faces` à son
    // `debut_modele` est la géométrie d'un autre bloc. On sort AVANT.
    if (p.section == 0xFFFFFFFFu) {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.uv = vec2<f32>(0.0);
        out.couche = 0u;
        out.ombre = 0.0;
        out.teinte = vec3<f32>(0.0);
        return out;
    }
    let f = faces[p.debut_modele + (inst - p.debut_face)];

    out.couche = f.couche;
    // La direction dans les trois bits du bas ; le bit 3 échange les axes
    // des uv (`HabillageFaces`).
    let dir = f.face & 7u;
    out.ombre = ombre_de(dir);
    out.teinte = decompresse(f.teinte);

    // Masquage : la face porte `cullface`, elle touche le bord du bloc (les
    // deux ont été pesés côté processeur, une fois par état), et le voisin de
    // ce côté est opaque. On rend alors un quad DÉGÉNÉRÉ — rien à dessiner,
    // et rien à brancher : un `discard` coûterait le fragment.
    let voisins = (p.local >> 24u) & 63u;
    if (f.cullable != 0u && (voisins & (1u << dir)) != 0u) {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        out.uv = vec2<f32>(0.0);
        return out;
    }

    let axe = dir >> 1u;
    let positif = (dir & 1u) == 1u;
    // Les deux axes du plan, dans l'ordre CROISSANT — le même que la passe
    // gloutonne. Les échanger retournerait deux faces sur six.
    var au = 0u;
    var av = 0u;
    switch axe {
        case 0u:     { au = 1u; av = 2u; }   // ±X : plan (Y, Z)
        case 1u:     { au = 0u; av = 2u; }   // ±Y : plan (X, Z)
        default:     { au = 0u; av = 1u; }   // ±Z : plan (X, Y)
    }
    // Six sommets, aucun index : les coins 0, 1, 2 puis 2, 1, 3 — le même
    // découpage que la passe gloutonne (`quad.wgsl`), et le même défaut s'il
    // manquait : un quart de chaque face jamais dessiné.
    var c = i;
    switch i {
        case 3u: { c = 2u; }
        case 4u: { c = 1u; }
        case 5u: { c = 3u; }
        default: {}
    }
    let u = f32(c & 1u);
    let v = f32((c >> 1u) & 1u);

    // `var` et non `let` : WGSL n'indexe un tableau par une VARIABLE que s'il
    // est en mémoire de fonction. Un `let` est une constante, et l'indexer par
    // `axe` ne compile pas.
    var mn = array<f32, 3>(f.min.x, f.min.y, f.min.z);
    var mx = array<f32, 3>(f.max.x, f.max.y, f.max.z);
    var coin = array<f32, 3>(0.0, 0.0, 0.0);
    coin[axe] = select(mn[axe], mx[axe], positif);
    coin[au] = mix(mn[au], mx[au], u);
    coin[av] = mix(mn[av], mx[av], v);

    let bloc = vec3<f32>(
        f32((p.local >> 0u) & 255u),
        f32((p.local >> 8u) & 255u),
        f32((p.local >> 16u) & 255u),
    );
    let seiziemes = origines[p.section].position.xyz
        + bloc * 16.0
        + vec3<f32>(coin[0], coin[1], coin[2]);
    out.clip = cam.vue_projection * vec4<f32>(seiziemes / 16.0, 1.0);
    out.monde = seiziemes / 16.0;
    out.face = dir | select(0u, 8u, mn[axe] == mx[axe]);

    // Les uv du modèle, en seizièmes, ramenées en 0..1 : celles du coin
    // (0, 0) du plan et du coin (1, 1), et `u` le long du second axe quand
    // les axes sont échangés — le SENS de la texture, variante tournée
    // comprise. Une dalle montre ainsi la MOITIÉ BASSE de sa texture, et non
    // la texture entière écrasée sur huit seizièmes.
    var st = vec2<f32>(u, v);
    if (((f.face >> 3u) & 1u) != 0u) { st = st.yx; }
    out.uv = vec2<f32>(mix(f.uv.x, f.uv.z, st.x), mix(f.uv.y, f.uv.w, st.y)) / 16.0;
    return out;
}


// ── La COUPE ────────────────────────────────────────────────────────────────
//
// La vue en plan, ou la coupe au niveau : rien ne se dessine au-dessus de la
// hauteur de coupe, et ce qu'elle TRANCHE se remplit d'un aplat — le poché
// d'un plan d'architecte. Sans lui, on verrait par la tranche l'envers des
// faces du fond, et un mur coupé se lirait comme un trou.
//
// Comment on reconnaît une tranche sans la calculer : la surface du mailleur
// est FERMÉE — c'est la frontière entre l'opaque et le reste —, donc sans
// coupe une face vue de DOS est toujours cachée par une face vue de face.
// Une face vue de dos qui gagne le test de profondeur ne se voit donc qu'à
// travers une coupe, et c'est exactement là que va le poché.

// La normale SORTANTE d'une face, dans l'ordre du mailleur : la face
// NÉGATIVE d'abord (−X +X −Y +Y −Z +Z), comme `ombre_de`.
fn normale(face: u32) -> vec3<f32> {
    let s = select(-1.0, 1.0, (face & 1u) == 1u);
    switch (face >> 1u) {
        case 0u:     { return vec3<f32>(s, 0.0, 0.0); }
        case 1u:     { return vec3<f32>(0.0, s, 0.0); }
        default:     { return vec3<f32>(0.0, 0.0, s); }
    }
}

fn vue_de_dos(face: u32, monde: vec3<f32>) -> bool {
    let vers_oeil = cam.oeil.xyz - monde * cam.oeil.w;
    return dot(normale(face), vers_oeil) < 0.0;
}

// L'aplat d'une tranche : sombre, hachuré à 45° DANS le plan de coupe — les
// hachures d'une coupe de mur, sur un plan comme sur une élévation. Les deux
// axes du plan sont ceux que la normale ne suit pas.
fn poche(monde: vec3<f32>) -> vec4<f32> {
    let axes = vec3<f32>(1.0) - abs(cam.coupe.xyz);
    let h = fract(dot(monde, axes) * 0.5);
    return vec4<f32>(select(vec3<f32>(0.035), vec3<f32>(0.10), h < 0.14), 1.0);
}

// La coupe est-elle active, et ce point est-il du côté qu'elle ÔTE ? La même
// règle que `Coupe::ote`, à l'identique : ce que la souris vise et ce que
// l'image montre ne peuvent pas diverger.
fn coupee() -> bool {
    return dot(cam.coupe.xyz, cam.coupe.xyz) > 0.25;
}

fn ote(monde: vec3<f32>) -> bool {
    return coupee() && dot(cam.coupe.xyz, monde) > cam.coupe.w;
}


@fragment
fn fs(e: Sortie) -> @location(0) vec4<f32> {
    let c = textureSample(atlas, echantillonneur, e.uv, i32(e.couche));
    if (coupee()) {
        if (ote(e.monde)) {
            discard;
        }
        // **Un cuboïde PLAT n'a pas d'intérieur** : un rail, une fleur en
        // croix sont un plan dont les deux faces se superposent. Celle vue de
        // dos gagnerait le test de profondeur une fois sur deux — à égalité,
        // c'est l'ordre de dessin qui tranche — et le rail sortirait en aplat.
        if ((e.face & 8u) == 0u && vue_de_dos(e.face & 7u, e.monde)) {
            return poche(e.monde);
        }
    }
    // Un bloc-modèle est fait de textures TROUÉES — une grille, un feuillage,
    // un barreau de clôture. Sans le rejet, la partie transparente sortirait
    // en noir et chaque escalier porterait un carré opaque.
    if c.a < 0.5 {
        discard;
    }
    return vec4<f32>(c.rgb * e.ombre * e.teinte, 1.0);
}
