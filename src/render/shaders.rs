//! GLSL. Every lit surface goes through the same light, shadow and fog code,
//! so trees look the same at every distance and at night.

pub const HEAD: &str = "#version 300 es
precision highp float;
precision highp int;
precision highp sampler2DArray;
precision highp sampler2DArrayShadow;
";

pub const NOISE: &str = r#"
uint uhash(ivec2 p) {
    uint h = uint(p.x) * 1597334677u ^ uint(p.y) * 3812015801u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h ^= h >> 13u;
    h *= 3266489917u;
    return h ^ (h >> 16u);
}
float uh01(ivec2 p) { return float(uhash(p) >> 8u) / 16777216.0; }
float unoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = p - i;
    vec2 u = f * f * (3.0 - 2.0 * f);
    ivec2 q = ivec2(i);
    return mix(mix(uh01(q), uh01(q + ivec2(1, 0)), u.x), mix(uh01(q + ivec2(0, 1)), uh01(q + ivec2(1, 1)), u.x), u.y);
}
float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
float fbm3(vec2 p) { return unoise(p) * 0.5 + unoise(p * 2.03 + 7.1) * 0.3 + unoise(p * 4.07 - 3.7) * 0.2; }
float fbm5(vec2 p) {
    float a = 0.0;
    float w = 0.5;
    for (int i = 0; i < 5; i++) {
        a += unoise(p) * w;
        p = p * 2.03 + vec2(5.2, 1.3);
        w *= 0.5;
    }
    return a / 0.96875;
}
"#;

/// Uniforms and functions for lighting, shadows, fog and the sky colour.
pub const LIGHT: &str = r#"
uniform vec3 u_cam;
uniform vec3 u_viewFwd;
uniform vec3 u_lightDir;
uniform vec3 u_lightCol;
uniform vec3 u_sunDir;
uniform vec3 u_skyAmb;
uniform vec3 u_groundAmb;
uniform vec3 u_fogCol;
uniform vec3 u_glowCol;
uniform vec3 u_top;
uniform vec3 u_horizon;
uniform float u_fogDensity;
uniform float u_fogFar;
uniform float u_time;
uniform float u_night;
uniform float u_exposure;
uniform mat4 u_csm[3];
uniform vec4 u_split;
uniform highp sampler2DArrayShadow u_shadow;
uniform vec3 u_firePos;
uniform float u_fire;
uniform vec3 u_headA;
uniform vec3 u_headB;
uniform vec3 u_headDir;
uniform float u_head;

const vec2 POISSON[6] = vec2[6](vec2(0.0, 0.0), vec2(0.95, 0.24), vec2(-0.55, 0.88), vec2(-0.78, -0.62), vec2(0.36, -0.97), vec2(1.1, -0.42));

// Light reaching a point beyond the last cascade: trees set this from height so trunks under
// the canopy stay as dark far away as they are in the shadow map up close.
float g_farShadow = 1.0;
float canopyShadow(float h) { return mix(0.35, 1.0, smoothstep(3.0, 17.0, h)); }
float shadowAt(vec3 wp, vec3 n) {
    // Without a shadow map (low quality levels) the canopy rule stands in, so the
    // forest keeps its darkness instead of turning into a sunlit park.
    if (u_split.w < 0.5) return g_farShadow * 0.6;
    float vz = dot(wp - u_cam, u_viewFwd);
    if (vz > u_split.z) return g_farShadow;
    int c = vz < u_split.x ? 0 : (vz < u_split.y ? 1 : 2);
    float span = c == 0 ? u_split.x : (c == 1 ? u_split.y : u_split.z);
    float texel = span * 2.6 / 1536.0;
    float ndl = dot(n, u_lightDir);
    vec3 p = wp + n * texel * (ndl > 0.0 ? 1.6 : 0.4) + u_lightDir * texel * 1.2;
    vec4 sc = u_csm[c] * vec4(p, 1.0);
    vec3 s = sc.xyz * 0.5 + 0.5;
    float a = hash12(gl_FragCoord.xy) * 6.2832;
    mat2 r = mat2(cos(a), sin(a), -sin(a), cos(a));
    float sum = 0.0;
    float rad = (c == 0 ? 1.6 : 1.2) / 1536.0;
    for (int i = 0; i < 6; i++) {
        sum += texture(u_shadow, vec4(s.xy + r * POISSON[i] * rad, float(c), s.z - 0.0004));
    }
    sum /= 6.0;
    float fade = smoothstep(u_split.z * 0.82, u_split.z, vz);
    return mix(sum, g_farShadow, fade);
}

vec3 lamp(vec3 wp, vec3 n, vec3 pos) {
    vec3 l = wp - pos;
    float d = length(l);
    vec3 ld = l / max(d, 0.001);
    float cone = smoothstep(0.62, 0.97, dot(ld, normalize(u_headDir)));
    return vec3(1.0, 0.88, 0.66) * max(dot(n, -ld), 0.0) * u_head * cone * 30.0 / (1.0 + d * d * 0.03);
}

vec3 shade(vec3 alb, vec3 n, vec3 wp, float ao, float sh, float trans) {
    vec3 v = normalize(u_cam - wp);
    float ndl = dot(n, u_lightDir);
    vec3 col = alb * u_lightCol * max(ndl, 0.0) * sh;
    if (trans > 0.0) {
        float back = pow(clamp(dot(-v, u_lightDir), 0.0, 1.0), 4.0);
        col += alb * u_lightCol * sh * trans * (0.3 * max(-ndl, 0.0) + back * 1.1);
    }
    float hemi = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    col += alb * mix(u_groundAmb, u_skyAmb, hemi) * ao;
    if (u_fire > 0.01) {
        vec3 l = u_firePos - wp;
        float d = length(l);
        col += alb * vec3(1.0, 0.42, 0.12) * max(dot(n, l / max(d, 0.001)), 0.0) * u_fire * 9.0 / (1.0 + d * d * 0.08);
    }
    if (u_head > 0.01) {
        col += alb * (lamp(wp, n, u_headA) + lamp(wp, n, u_headB));
    }
    return col;
}

vec3 fogTint(vec3 dir) {
    float m = max(dot(dir, u_sunDir), 0.0);
    float g = pow(m, 5.0) * 0.55 + pow(m, 40.0) * 0.45;
    return mix(u_fogCol, u_glowCol, g * (1.0 - u_night * 0.8) * smoothstep(-0.25, 0.05, u_sunDir.y));
}

float fogAmount(vec3 wp) {
    vec3 d = wp - u_cam;
    float dist = length(d);
    float k = 0.045;
    float h0 = u_cam.y - 4.0;
    float h1 = wp.y - 4.0;
    float dh = h1 - h0;
    float integ = abs(dh) > 0.05 ? (exp(-k * h0) - exp(-k * h1)) / (k * dh) : exp(-k * h0);
    float depth = u_fogDensity * dist * (1.0 + 7.0 * clamp(integ, 0.0, 3.0));
    float f = 1.0 - exp(-depth);
    if (u_fogDensity > 0.0018) {
        float bank = fbm3(wp.xz * 0.012 + vec2(u_time * 0.006, 0.0));
        f = max(f, smoothstep(0.35, 0.75, bank) * smoothstep(0.0018, 0.005, u_fogDensity) * smoothstep(8.0, 60.0, dist) * 0.8);
    }
    return clamp(max(f, smoothstep(u_fogFar * 0.7, u_fogFar, dist)), 0.0, 1.0);
}

vec3 applyFog(vec3 c, vec3 wp) {
    vec3 d = wp - u_cam;
    return mix(c, fogTint(normalize(d)), fogAmount(wp));
}

vec3 skyColor(vec3 rd, bool clouds) {
    float y = rd.y;
    vec3 sky = mix(u_horizon, u_top, pow(clamp(y, 0.0, 1.0), 0.45));
    float mu = max(dot(rd, u_sunDir), 0.0);
    float day = 1.0 - u_night;
    sky += u_glowCol * (pow(mu, 6.0) * 0.32 + pow(mu, 64.0) * 0.7) * day * smoothstep(-0.2, 0.05, u_sunDir.y);
    if (clouds && y > -0.02) {
        vec2 cuv = rd.xz / (y + 0.11) * 0.55 + vec2(u_time * 0.0018, u_time * 0.0006);
        float c = fbm5(cuv * 1.3);
        float cover = 0.5 - 0.06 * sin(u_time * 0.0007);
        float dens = smoothstep(cover, cover + 0.22, c);
        float self = fbm5(cuv * 1.3 + u_sunDir.xz * 0.12);
        float lit = clamp(0.55 + (c - self) * 3.5, 0.0, 1.0);
        vec3 shadowCol = mix(u_horizon, u_skyAmb, 0.5) * 0.75;
        vec3 litCol = u_lightCol * 0.9 * day + u_skyAmb * 0.55;
        vec3 cloud = mix(shadowCol, litCol, lit);
        cloud += u_glowCol * pow(mu, 8.0) * 0.6 * day * (1.0 - dens * 0.5);
        sky = mix(sky, cloud, dens * smoothstep(-0.02, 0.16, y) * 0.92);
    }
    float toFog = 1.0 - smoothstep(-0.03, 0.2, y);
    return mix(sky, fogTint(rd), toFog);
}

vec3 toneMap(vec3 c) {
    c = max(c * u_exposure, vec3(0.0));
    c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    return pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
}

vec3 srgbToLinear(vec3 c) { return pow(c, vec3(2.2)); }
"#;

pub const SKY_VS: &str = r#"
out vec2 v_ndc;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    v_ndc = p;
    gl_Position = vec4(p, 0.9999, 1.0);
}
"#;

pub const SKY_FS: &str = r#"
uniform mat4 u_invVP;
in vec2 v_ndc;
out vec4 o0;
vec3 stars(vec3 rd) {
    vec3 q = rd * 260.0;
    vec3 cell = floor(q);
    float h = uh01(ivec2(int(cell.x) * 7919 + int(cell.z), int(cell.y) * 104729 + int(cell.z) * 31));
    if (h < 0.9975) return vec3(0.0);
    vec3 f = q - cell - 0.5;
    float d = length(f);
    float tw = 0.75 + 0.25 * sin(u_time * 2.0 + h * 500.0);
    return vec3(0.9, 0.93, 1.0) * smoothstep(0.32, 0.0, d) * (h - 0.9975) * 400.0 * tw;
}
void main() {
    vec4 a = u_invVP * vec4(v_ndc, -1.0, 1.0);
    vec4 b = u_invVP * vec4(v_ndc, 1.0, 1.0);
    vec3 rd = normalize(b.xyz / b.w - a.xyz / a.w);
    vec3 col = skyColor(rd, true);
    float day = 1.0 - u_night;
    float disk = smoothstep(0.99962, 0.9998, dot(rd, u_sunDir));
    col += u_glowCol * disk * 40.0 * day * smoothstep(-0.02, 0.02, rd.y);
    vec3 moonDir = normalize(-u_sunDir + vec3(0.0, 0.25, 0.0));
    float m = dot(rd, moonDir);
    if (u_night > 0.01) {
        float up = smoothstep(0.0, 0.25, rd.y);
        col += stars(rd) * u_night * up * (1.0 - smoothstep(0.995, 0.9995, m));
        col += vec3(0.25, 0.3, 0.42) * (pow(max(m, 0.0), 30.0) * 0.22 + pow(max(m, 0.0), 900.0) * 0.5) * u_night;
    }
    // Moon disc: a lit sphere with maria, larger than life so it reads on a phone.
    const float MOON_R = 0.022;
    if (m > cos(MOON_R * 1.05)) {
        vec3 t = normalize(cross(moonDir, vec3(0.0, 1.0, 0.0)));
        vec3 bt = cross(t, moonDir);
        vec2 q = vec2(dot(rd, t), dot(rd, bt)) / MOON_R;
        float r = length(q);
        float z = sqrt(max(1.0 - r * r, 0.0));
        vec3 sn = normalize(q.x * t + q.y * bt - z * moonDir);
        float lit = smoothstep(-0.08, 0.25, dot(sn, u_sunDir + moonDir * 0.35));
        float maria = 0.72 + 0.28 * smoothstep(0.35, 0.65, fbm3(q * 2.3 + 4.1));
        maria *= 0.9 + 0.1 * fbm3(q * 9.0 + 1.3);
        float limb = 0.75 + 0.25 * z;
        float edge = smoothstep(1.0, 0.94, r);
        float vis = mix(0.22, 1.0, u_night) * smoothstep(-0.03, 0.03, moonDir.y);
        vec3 moon = vec3(0.92, 0.93, 0.98) * maria * limb * (0.03 + lit) * mix(0.9, 1.5, u_night);
        col = mix(col, max(col, moon), edge * vis);
    }
    o0 = vec4(toneMap(col), 1.0);
}
"#;

/// Terrain: near chunks and far tiles share the shader. Far tiles sink under
/// the near ground and grow a canopy shell where the forest stands.
pub const TERRAIN_VS: &str = r#"
uniform mat4 u_vp;
uniform vec3 u_cam;
uniform float u_far;
uniform float u_nearR;
in vec3 a_pos;
in vec3 a_nrm;
in vec4 a_col;
out vec3 v_wp;
out vec3 v_n;
out vec4 v_col;
out float v_canopy;
void main() {
    vec3 p = a_pos;
    float canopy = 0.0;
    if (u_far > 0.5) {
        float d = distance(p.xz, u_cam.xz);
        float sink = 1.0 - smoothstep(u_nearR - 50.0, u_nearR, d);
        canopy = a_col.r * smoothstep(360.0, 560.0, d);
        p.y += canopy * 15.0 - sink * 3.0 - d * 0.002;
    }
    v_wp = p;
    v_n = a_nrm;
    v_col = a_col;
    v_canopy = canopy;
    gl_Position = u_vp * vec4(p, 1.0);
}
"#;

pub const TERRAIN_FS: &str = r#"
uniform sampler2DArray u_gc;
uniform sampler2DArray u_gn;
uniform float u_z0;
uniform float u_z1;
in vec3 v_wp;
in vec3 v_n;
in vec4 v_col;
in float v_canopy;
out vec4 o0;

const float L_NEEDLES = 0.0;
const float L_MOSS = 1.0;
const float L_LITTER = 2.0;
const float L_ROCK = 3.0;
const float L_PATH = 4.0;
const float L_ASPHALT = 5.0;
const float L_GRAVEL = 6.0;
const float L_GRASS = 7.0;
const float L_SOIL = 8.0;
const float SCALE[9] = float[9](0.42, 0.36, 0.4, 0.22, 0.36, 0.28, 0.5, 0.45, 0.38);

float spineX(float z) {
    float x = sin(z * 0.011) * 7.0;
    if (z >= 280.0) {
        float t = z - 280.0;
        x += sin(t * 0.0065) * 18.0 + sin(t * 0.017) * 6.0;
    }
    return x;
}
float spineSlope(float z) {
    float e = 2.5;
    return (spineX(z + e) - spineX(z - e)) / (2.0 * e);
}
float trailField(vec2 p) { return unoise(p / 230.0) * 0.72 + unoise(p / 97.0 + vec2(17.0, -5.0)) * 0.28; }
float trailMask(vec2 p) { return smoothstep(0.3, 0.42, unoise(p / 420.0 + vec2(40.0, -12.0))) * smoothstep(70.0, 130.0, p.y); }
float trailDist(vec2 p) {
    float n = trailField(p);
    float gx = trailField(p + vec2(1.0, 0.0)) - trailField(p - vec2(1.0, 0.0));
    float gz = trailField(p + vec2(0.0, 1.0)) - trailField(p - vec2(0.0, 1.0));
    float g = length(vec2(gx, gz)) * 0.5;
    float f = fract(n * 2.6 + 0.5) - 0.5;
    return abs(f) / max(2.6 * g, 1e-4);
}

void hexTri(vec2 uv, out vec3 w, out ivec2 v1, out ivec2 v2, out ivec2 v3) {
    vec2 st = uv * 3.4641;
    vec2 sk = vec2(st.x - 0.57735027 * st.y, 1.15470054 * st.y);
    vec2 base = floor(sk);
    vec3 t = vec3(sk - base, 0.0);
    t.z = 1.0 - t.x - t.y;
    float s = step(0.0, -t.z);
    float s2 = 2.0 * s - 1.0;
    w = vec3(-t.z * s2, s - t.y * s2, s - t.x * s2);
    ivec2 b = ivec2(base);
    int si = int(s);
    v1 = b + ivec2(si, si);
    v2 = b + ivec2(si, 1 - si);
    v3 = b + ivec2(1 - si, si);
}

// Photographed moss and lawn are far greener than a spruce forest floor in shade.
vec3 grade(float layer, vec3 alb) {
    float l = dot(alb, vec3(0.3, 0.55, 0.15));
    if (layer == L_GRASS) return mix(vec3(l), alb, 0.72) * vec3(0.9, 1.0, 0.76) * 0.72;
    if (layer == L_MOSS) return mix(vec3(l), alb, 0.36) * vec3(0.96, 0.96, 0.62) * 0.6;
    if (layer == L_NEEDLES || layer == L_LITTER) return mix(vec3(l), alb, 0.72) * 0.82;
    return alb;
}

void sampleLayer(float layer, vec2 wuv, bool hex, out vec3 alb, out vec3 nrm, out float h) {
    vec2 uv = wuv * SCALE[int(layer)];
    vec2 dx = dFdx(uv);
    vec2 dy = dFdy(uv);
    if (!hex) {
        vec4 c = textureGrad(u_gc, vec3(uv, layer), dx, dy);
        vec4 n = textureGrad(u_gn, vec3(uv, layer), dx, dy);
        alb = c.rgb;
        nrm = vec3(n.rg * 2.0 - 1.0, 0.0);
        h = n.b;
        alb = grade(layer, alb);
        return;
    }
    vec3 w;
    ivec2 v1, v2, v3;
    hexTri(uv * 0.5, w, v1, v2, v3);
    vec2 o1 = vec2(uh01(v1), uh01(v1 + ivec2(37, 11)));
    vec2 o2 = vec2(uh01(v2), uh01(v2 + ivec2(37, 11)));
    vec2 o3 = vec2(uh01(v3), uh01(v3 + ivec2(37, 11)));
    vec4 c1 = textureGrad(u_gc, vec3(uv + o1, layer), dx, dy);
    vec4 c2 = textureGrad(u_gc, vec3(uv + o2, layer), dx, dy);
    vec4 c3 = textureGrad(u_gc, vec3(uv + o3, layer), dx, dy);
    vec4 n1 = textureGrad(u_gn, vec3(uv + o1, layer), dx, dy);
    vec4 n2 = textureGrad(u_gn, vec3(uv + o2, layer), dx, dy);
    vec4 n3 = textureGrad(u_gn, vec3(uv + o3, layer), dx, dy);
    vec3 hw = vec3(n1.b, n2.b, n3.b);
    vec3 bw = pow(w, vec3(5.0)) * (0.35 + hw);
    bw /= max(bw.x + bw.y + bw.z, 1e-4);
    alb = c1.rgb * bw.x + c2.rgb * bw.y + c3.rgb * bw.z;
    vec4 n = n1 * bw.x + n2 * bw.y + n3 * bw.z;
    nrm = vec3(n.rg * 2.0 - 1.0, 0.0);
    h = n.b;
    alb = grade(layer, alb);
}

void main() {
    vec3 wp = v_wp;
    vec3 ng = normalize(v_n);
    float dist = distance(wp, u_cam);
    vec2 xz = wp.xz;
    float forest = smoothstep(0.02, 0.22, v_col.r);
    float wet = v_col.g;

    float roadSpan = 1.0 - smoothstep(640.0, 780.0, abs(xz.x));
    float az = abs(xz.y);
    float edgeN = (unoise(xz * 0.9) - 0.5) * 0.35;
    float asphalt = (1.0 - smoothstep(3.3, 3.55, az + edgeN * 0.3)) * roadSpan;
    float gravel = (1.0 - smoothstep(4.6, 6.2, az + edgeN * 2.0)) * roadSpan * (1.0 - asphalt);
    float path = 0.0;
    float pathEdge = 0.0;
    if (xz.y > 3.5 && xz.y > u_z0 && xz.y < u_z1) {
        float sl = spineSlope(xz.y);
        float d = abs(xz.x - spineX(xz.y)) / sqrt(1.0 + sl * sl);
        float w = mix(3.6, 1.35, smoothstep(4.0, 34.0, xz.y));
        float wob = (fbm3(xz * 0.35) - 0.5) * 0.9;
        path = 1.0 - smoothstep(w * 0.42, w * 0.72, d + wob);
        pathEdge = 1.0 - smoothstep(w * 0.6, w * 1.6, d + wob);
        path *= smoothstep(u_z0, u_z0 + 6.0, xz.y);
    }
    if (xz.y > 70.0 && dist < 900.0) {
        float m = trailMask(xz);
        if (m > 0.0) {
            float td = trailDist(xz) + (fbm3(xz * 0.4) - 0.5) * 0.5;
            path = max(path, m * (1.0 - smoothstep(0.42, 0.9, td)));
            pathEdge = max(pathEdge, m * (1.0 - smoothstep(0.7, 2.0, td)));
        }
    }
    path *= 1.0 - asphalt;

    float slope = 1.0 - ng.y;
    float n1 = fbm3(xz * 0.045);
    float n2 = fbm3(xz * 0.13 + 3.0);
    float n3 = fbm3(xz * 0.021 - 9.0);
    float rock = smoothstep(0.32, 0.5, slope + (n3 - 0.5) * 0.25);
    float ground = 1.0 - asphalt - gravel;
    float open = (1.0 - forest) * ground;

    float w[9];
    w[0] = forest * (1.0 - smoothstep(0.5, 0.68, n1 + wet * 0.3)) * 1.1;
    w[1] = forest * smoothstep(0.52, 0.7, n1 + wet * 0.3) * 0.9;
    w[2] = forest * smoothstep(0.5, 0.7, n2) * 0.9 + open * 0.2;
    w[3] = rock * 1.6;
    w[4] = path * 3.0;
    w[5] = asphalt * 4.0;
    w[6] = gravel * 3.0;
    w[7] = open * 1.2 * (1.0 - smoothstep(0.55, 0.8, n2) * 0.5);
    w[8] = pathEdge * (1.0 - path) * 0.9 + forest * smoothstep(0.62, 0.78, n3) * 0.6;
    for (int i = 0; i < 9; i++) {
        if (i != 3 && i != 4 && i != 5) w[i] *= 1.0 - rock * 0.85;
        if (i != 4 && i != 5 && i != 6) w[i] *= 1.0 - path;
        if (i < 5 || i > 6) w[i] *= 1.0 - asphalt;
    }

    // Keep the three strongest layers.
    float l0 = 0.0, l1 = 0.0, l2 = 0.0;
    float w0 = -1.0, w1 = -1.0, w2 = -1.0;
    for (int i = 0; i < 9; i++) {
        float v = w[i];
        float fi = float(i);
        if (v > w0) { w2 = w1; l2 = l1; w1 = w0; l1 = l0; w0 = v; l0 = fi; }
        else if (v > w1) { w2 = w1; l2 = l1; w1 = v; l1 = fi; }
        else if (v > w2) { w2 = v; l2 = fi; }
    }
    float sum = max(w0 + w1 + w2, 1e-4);
    w0 /= sum; w1 /= sum; w2 /= sum;

    bool hex = dist < 70.0;
    vec3 a0, a1, a2, t0, t1, t2;
    float h0, h1, h2;
    sampleLayer(l0, xz, hex, a0, t0, h0);
    sampleLayer(l1, xz, hex, a1, t1, h1);
    if (w2 > 0.02 && dist < 160.0) {
        sampleLayer(l2, xz, hex, a2, t2, h2);
    } else {
        a2 = a0; t2 = t0; h2 = 0.0; w2 = 0.0;
    }
    vec3 hb = vec3(h0 * 0.7 + w0 * 1.6, h1 * 0.7 + w1 * 1.6, h2 * 0.7 + w2 * 1.6);
    hb.z = w2 > 0.0 ? hb.z : -9.0;
    float hm = max(max(hb.x, hb.y), hb.z) - 0.28;
    vec3 bw = max(hb - hm, vec3(0.0));
    bw /= max(bw.x + bw.y + bw.z, 1e-4);
    vec3 alb = a0 * bw.x + a1 * bw.y + a2 * bw.z;
    vec3 tn = t0 * bw.x + t1 * bw.y + t2 * bw.z;

    alb *= 0.82 + 0.36 * fbm3(xz * 0.018 + 2.0);
    alb *= mix(vec3(1.0), vec3(0.85, 0.95, 0.8), wet * forest * 0.6);

    vec3 t = normalize(vec3(1.0, 0.0, 0.0) - ng * ng.x);
    vec3 b = normalize(cross(t, ng));
    float bump = mix(1.0, 0.35, smoothstep(30.0, 140.0, dist));
    vec3 n = normalize(ng + (t * tn.x - b * tn.y) * bump);

    float ao = 0.75 + 0.25 * ng.y;
    ao *= mix(1.0, 0.72, forest * (1.0 - path) * smoothstep(0.35, 0.75, n2));
    // The canopy hides most of the sky from the forest floor.
    ao *= 1.0 - 0.45 * forest * (1.0 - path * 0.4);

    if (v_canopy > 0.01) {
        float blob = fbm3(xz * 0.09);
        float blob2 = fbm3(xz * 0.31 + 4.0);
        vec3 crown = mix(vec3(0.022, 0.04, 0.022), vec3(0.06, 0.085, 0.04), blob * 0.7 + blob2 * 0.3);
        vec3 cn = normalize(ng + vec3(blob - 0.5, 0.0, blob2 - 0.5) * 1.6);
        float c = smoothstep(0.0, 0.35, v_canopy);
        alb = mix(alb, crown, c);
        n = normalize(mix(n, cn, c));
        ao = mix(ao, 0.55 + 0.45 * blob, c);
    }

    g_farShadow = mix(1.0, 0.55, forest * (1.0 - smoothstep(0.0, 0.35, v_canopy)));
    float sh = shadowAt(wp, ng);
    vec3 col = shade(alb, n, wp, ao, sh, 0.0);
    if (asphalt > 0.3) {
        vec3 v = normalize(u_cam - wp);
        vec3 r = reflect(-u_lightDir, n);
        col += u_lightCol * pow(max(dot(r, v), 0.0), 30.0) * 0.08 * asphalt * sh;
    }
    o0 = vec4(toneMap(applyFog(col, wp)), 1.0);
}
"#;

/// Asset meshes. Classes: 0 bark/wood, 1 foliage cards, 2 mossy surfaces.
pub const MODEL_VS: &str = r#"
uniform mat4 u_vp;
uniform float u_time;
uniform vec3 u_cam;
uniform float u_windAmp;
in vec3 a_pos;
in vec4 a_nrm;
in vec2 a_uv;
in vec4 a_x;
in vec4 a_i0;
in vec4 a_i1;
out vec3 v_wp;
out vec3 v_n;
out vec2 v_uv;
out float v_ao;
flat out float v_layer;
flat out float v_class;
flat out float v_seed;
flat out float v_dist;
out float v_under;
out float v_h;
mat3 tiltTo(vec2 g) {
    float l2 = dot(g, g);
    if (l2 < 1e-6) return mat3(1.0);
    vec3 n = vec3(g.x, sqrt(max(1.0 - l2, 0.0)), g.y);
    vec3 axis = normalize(vec3(n.z, 0.0, -n.x));
    float c = n.y;
    float s = sqrt(l2);
    float t = 1.0 - c;
    return mat3(
        t * axis.x * axis.x + c, t * axis.x * axis.y + s * axis.z, t * axis.x * axis.z - s * axis.y,
        t * axis.x * axis.y - s * axis.z, t * axis.y * axis.y + c, t * axis.y * axis.z + s * axis.x,
        t * axis.x * axis.z + s * axis.y, t * axis.y * axis.z - s * axis.x, t * axis.z * axis.z + c);
}
void main() {
    float sc = a_i0.w;
    float yaw = a_i1.x;
    float c = cos(yaw);
    float s = sin(yaw);
    vec3 p = a_pos * sc;
    vec3 r = vec3(p.x * c - p.z * s, p.y, p.x * s + p.z * c);
    vec3 nn = a_nrm.xyz;
    vec3 rn = vec3(nn.x * c - nn.z * s, nn.y, nn.x * s + nn.z * c);
    mat3 tilt = tiltTo(a_i1.yz);
    r = tilt * r;
    rn = tilt * rn;
    float wind = a_x.z / 255.0;
    float seed = a_i1.w;
    float ph = a_x.w / 255.0 * 6.2832;
    vec2 wdir = vec2(0.92, 0.38);
    float gust = 0.6 + 0.4 * sin(u_time * 0.21 + a_i0.x * 0.01);
    float sway = sin(u_time * 0.62 + seed * 31.0) * 0.6 + sin(u_time * 1.37 + seed * 17.0) * 0.3;
    float flutter = sin(u_time * 3.4 + ph + a_pos.y * 2.0) * 0.5 + sin(u_time * 5.1 + ph * 1.7) * 0.3;
    float hgt = clamp(a_pos.y, 0.0, 30.0);
    vec2 off = wdir * (sway * gust * 0.004 * hgt * hgt * wind + flutter * wind * 0.05) * u_windAmp;
    r.xz += off * min(sc, 1.6);
    vec3 wp = a_i0.xyz + r;
    v_wp = wp;
    v_n = rn;
    v_uv = a_uv;
    v_ao = a_nrm.w;
    v_layer = a_x.x;
    v_class = a_x.y;
    v_seed = seed;
    v_dist = distance(a_i0.xz, u_cam.xz);
    // Low down, the crowns overhead take most of the sky light.
    v_under = mix(0.68, 1.0, smoothstep(0.0, 10.0, r.y));
    v_h = r.y;
    gl_Position = u_vp * vec4(wp, 1.0);
}
"#;

pub const MODEL_FS: &str = r#"
uniform sampler2DArray u_bc;
uniform sampler2DArray u_bn;
uniform sampler2DArray u_lc;
uniform sampler2DArray u_ln;
uniform sampler2DArray u_gc;
uniform float u_mode;
uniform vec4 u_band;
in vec3 v_wp;
in vec3 v_n;
in vec2 v_uv;
in float v_ao;
flat in float v_layer;
flat in float v_class;
flat in float v_seed;
flat in float v_dist;
in float v_under;
in float v_h;
layout(location = 0) out vec4 o0;
layout(location = 1) out vec4 o1;

mat3 cotangent(vec3 n, vec3 p, vec2 uv) {
    vec3 dp1 = dFdx(p);
    vec3 dp2 = dFdy(p);
    vec2 du1 = dFdx(uv);
    vec2 du2 = dFdy(uv);
    vec3 dp2p = cross(dp2, n);
    vec3 dp1p = cross(n, dp1);
    vec3 t = dp2p * du1.x + dp1p * du2.x;
    vec3 b = dp2p * du1.y + dp1p * du2.y;
    float im = inversesqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    return mat3(t * im, -b * im, n);
}

// Coverage shrinks as alpha is averaged down the mip chain; scale it back up.
float mipLevel(vec2 uv, vec2 size) {
    vec2 dx = dFdx(uv * size);
    vec2 dy = dFdy(uv * size);
    return max(0.5 * log2(max(dot(dx, dx), dot(dy, dy))), 0.0);
}

void main() {
    bool foliage = v_class > 0.5 && v_class < 1.5;
    if (u_mode < 0.5) {
        float h = hash12(gl_FragCoord.xy + vec2(v_seed * 91.0, v_seed * 37.0));
        if (u_band.y > 0.0 && h >= smoothstep(u_band.x, u_band.y, v_dist)) discard;
        if (h < smoothstep(u_band.z, u_band.w, v_dist)) discard;
    }
    vec4 tex;
    vec3 tn;
    if (foliage) {
        tex = texture(u_lc, vec3(v_uv, v_layer));
        tex.a *= 1.0 + mipLevel(v_uv, vec2(textureSize(u_lc, 0).xy)) * 0.45;
        if (u_mode > 0.5 && u_mode < 1.5) {
            if (tex.a < 0.5) discard;
            o0 = vec4(0.0);
            return;
        }
        if (tex.a < 0.3) discard;
        tn = texture(u_ln, vec3(v_uv, v_layer)).xyz * 2.0 - 1.0;
    } else {
        if (u_mode > 0.5 && u_mode < 1.5) {
            o0 = vec4(0.0);
            return;
        }
        tex = texture(u_bc, vec3(v_uv, v_layer));
        tn = texture(u_bn, vec3(v_uv, v_layer)).xyz * 2.0 - 1.0;
    }
    vec3 n = normalize(v_n);
    if (!gl_FrontFacing) n = -n;
    vec3 alb = tex.rgb;
    if (foliage) {
        float l = dot(alb, vec3(0.3, 0.55, 0.15));
        alb = mix(vec3(l), alb, 0.82) * vec3(0.7, 0.86, 0.64);
        // Sprig stems are brown; past a few metres they should melt into the needle mass.
        float stem = clamp((alb.r - alb.g * 0.92) * 8.0 + 0.35, 0.0, 1.0) * smoothstep(4.0, 22.0, v_dist);
        alb = mix(alb, vec3(0.62, 0.8, 0.48) * l * 1.15, stem * 0.85);
    }
    float vary = 0.88 + 0.24 * fract(v_seed * 13.17);
    alb *= vary;
    mat3 tbn = cotangent(n, v_wp, v_uv);
    vec3 nm = normalize(tbn * vec3(tn.xy * (foliage ? 0.6 : 1.0), max(tn.z, 0.2)));
    if (v_class > 1.5) {
        float up = clamp(nm.y, 0.0, 1.0);
        float m = smoothstep(0.45, 0.85, up + (fbm3(v_wp.xz * 1.7 + v_wp.y) - 0.5) * 0.5);
        vec3 moss = texture(u_gc, vec3(v_wp.xz * 0.9, 1.0)).rgb;
        alb = mix(alb, moss * 0.9, m * 0.75);
    }
    float ao = v_ao;
    if (foliage) {
        vec3 view = normalize(u_cam - v_wp);
        if (dot(nm, view) < 0.0) nm = reflect(nm, n);
    }
    if (u_mode > 1.5) {
        o0 = vec4(alb, foliage ? tex.a : 1.0);
        o1 = vec4(nm * 0.5 + 0.5, ao);
        return;
    }
    g_farShadow = canopyShadow(v_h);
    float sh = shadowAt(v_wp, n);
    // Crowns hand over to the same canopy rule the impostors use, so LOD1 and
    // impostors at the switch distance carry the same light.
    if (foliage) sh = mix(sh, g_farShadow, smoothstep(35.0, 100.0, v_dist));
    vec3 col = shade(alb, nm, v_wp, ao * v_under, sh, foliage ? 0.4 : 0.0);
    col = applyFog(col, v_wp);
    float a = 1.0;
    if (foliage) {
        a = clamp((tex.a - 0.5) / max(fwidth(tex.a), 1e-4) + 0.5, 0.0, 1.0);
    }
    o0 = vec4(toneMap(col), a);
    o1 = vec4(0.0);
}
"#;

pub const IMPOSTOR_VS: &str = r#"
uniform mat4 u_vp;
uniform vec3 u_cam;
uniform vec4 u_imp[24];
in vec3 a_pos;
in vec4 a_i0;
in vec4 a_i1;
out vec3 v_wp;
out vec2 v_uv;
flat out float v_layer;
flat out float v_yaw;
flat out float v_seed;
flat out float v_dist;
flat out float v_slice;
flat out float v_blend;
out float v_h;
void main() {
    int layer = int(a_i1.y + 0.5);
    vec4 info = u_imp[layer];
    float sc = a_i0.w;
    vec3 to = u_cam - a_i0.xyz;
    to.y = 0.0;
    float len = length(to);
    vec3 dir = len > 0.001 ? to / len : vec3(0.0, 0.0, 1.0);
    vec3 right = normalize(cross(vec3(0.0, 1.0, 0.0), dir));
    float hw = info.x * sc;
    float y = mix(info.y, info.z, a_pos.y) * sc;
    vec3 wp = a_i0.xyz + right * a_pos.x * hw + vec3(0.0, y, 0.0);
    float ang = atan(dir.x, dir.z) + a_i1.x;
    float sl = fract(ang / 6.2831853) * 8.0;
    v_slice = floor(sl);
    v_blend = sl - floor(sl);
    v_wp = wp;
    v_uv = vec2(a_pos.x * 0.5 + 0.5, a_pos.y);
    v_layer = a_i1.y;
    v_yaw = a_i1.x;
    v_seed = a_i1.w;
    v_dist = len;
    v_h = y;
    gl_Position = u_vp * vec4(wp, 1.0);
}
"#;

pub const IMPOSTOR_FS: &str = r#"
uniform sampler2DArray u_ic;
uniform sampler2DArray u_in;
uniform vec4 u_band;
in vec3 v_wp;
in vec2 v_uv;
flat in float v_layer;
flat in float v_yaw;
flat in float v_seed;
flat in float v_dist;
flat in float v_slice;
flat in float v_blend;
in float v_h;
out vec4 o0;
void main() {
    float h = hash12(gl_FragCoord.xy + vec2(v_seed * 91.0, v_seed * 37.0));
    if (h >= smoothstep(u_band.x, u_band.y, v_dist)) discard;
    if (h < smoothstep(u_band.z, u_band.w, v_dist)) discard;
    float pick = hash12(gl_FragCoord.yx + vec2(3.0, v_seed * 11.0));
    float s = pick < v_blend ? mod(v_slice + 1.0, 8.0) : v_slice;
    vec2 inset = vec2(0.004, 0.002);
    vec2 uv = vec2((s + inset.x + v_uv.x * (1.0 - 2.0 * inset.x)) / 8.0, inset.y + v_uv.y * (1.0 - 2.0 * inset.y));
    vec2 tdx = dFdx(uv * vec2(1024.0, 256.0));
    vec2 tdy = dFdy(uv * vec2(1024.0, 256.0));
    // Past mip 4 a slice is a few texels wide: alpha averages into a solid card
    // and neighbouring slices bleed in, so far trees would turn into blocks.
    float lod = min(max(0.5 * log2(max(dot(tdx, tdx), dot(tdy, tdy))), 0.0), 4.0);
    vec4 c = textureLod(u_ic, vec3(uv, v_layer), lod);
    c.a *= 1.0 + lod * 0.3;
    if (c.a < 0.3) discard;
    vec4 nt = textureLod(u_in, vec3(uv, v_layer), lod);
    vec3 nm = nt.xyz * 2.0 - 1.0;
    float cy = cos(v_yaw);
    float sy = sin(v_yaw);
    vec3 n = normalize(vec3(nm.x * cy - nm.z * sy, nm.y, nm.x * sy + nm.z * cy));
    g_farShadow = canopyShadow(v_h);
    float sh = mix(shadowAt(v_wp, n), g_farShadow, smoothstep(35.0, 100.0, v_dist));
    vec3 col = shade(c.rgb, n, v_wp, nt.a * mix(0.68, 1.0, smoothstep(0.0, 10.0, v_h)), sh, 0.4);
    float a = clamp((c.a - 0.5) / max(fwidth(c.a), 1e-4) + 0.5, 0.0, 1.0);
    o0 = vec4(toneMap(applyFog(col, v_wp)), a);
}
"#;

/// Hand-built meshes: road props, cabin, tower, car, figures.
pub const STATIC_VS: &str = r#"
uniform mat4 u_vp;
uniform mat4 u_model;
in vec3 a_pos;
in vec3 a_nrm;
in vec4 a_col;
out vec3 v_wp;
out vec3 v_n;
out vec4 v_col;
out vec3 v_lp;
void main() {
    vec4 w = u_model * vec4(a_pos, 1.0);
    v_wp = w.xyz;
    v_lp = a_pos;
    v_n = mat3(u_model) * a_nrm;
    v_col = a_col;
    gl_Position = u_vp * w;
}
"#;

pub const STATIC_FS: &str = r#"
uniform sampler2DArray u_bc;
uniform sampler2DArray u_gc;
uniform float u_woodLayer;
in vec3 v_wp;
in vec3 v_n;
in vec4 v_col;
in vec3 v_lp;
out vec4 o0;
vec3 triplanar(sampler2DArray t, vec3 p, vec3 n, float layer, float scale) {
    vec3 w = pow(abs(n), vec3(4.0));
    w /= w.x + w.y + w.z;
    return texture(t, vec3(p.zy * scale, layer)).rgb * w.x + texture(t, vec3(p.xz * scale, layer)).rgb * w.y + texture(t, vec3(p.xy * scale, layer)).rgb * w.z;
}
void main() {
    vec3 n = normalize(v_n);
    if (!gl_FrontFacing) n = -n;
    float mat = v_col.a;
    vec3 base = srgbToLinear(v_col.rgb);
    if (mat > 1.5 && mat < 2.5) {
        o0 = vec4(toneMap(applyFog(base * 6.0, v_wp)), 1.0);
        return;
    }
    vec3 alb = base;
    if (mat > 4.5 && mat < 5.5) {
        vec3 wood = triplanar(u_bc, v_lp, n, u_woodLayer, 0.9);
        // Paint evens out the grain: keep the texture as a soft brightness variation only.
        float wl = dot(wood, vec3(0.3, 0.55, 0.15));
        vec3 paint = base * (0.5 + wl * 1.6);
        // Old falu paint: chalky and uneven, worn to grey wood in patches and
        // in rain streaks running down the logs.
        float patches = smoothstep(0.5, 0.82, fbm3(vec2(v_lp.x + v_lp.z, v_lp.y) * 1.4 + 3.0));
        float streaks = smoothstep(0.55, 0.9, fbm3(vec2((v_lp.x + v_lp.z) * 4.0, v_lp.y * 0.35)));
        float wear = clamp(patches * 0.55 + streaks * 0.45, 0.0, 1.0);
        vec3 grey = vec3(0.2, 0.18, 0.16) * (0.55 + wl * 2.2);
        alb = mix(paint, grey, wear * 0.5);
        float lum = dot(alb, vec3(0.3, 0.55, 0.15));
        alb = mix(vec3(lum), alb, 0.72) * (0.9 + 0.2 * fbm3(v_lp.xy * 7.0 + v_lp.zy * 5.0));
    } else if (mat > 5.5 && mat < 6.5) {
        alb = triplanar(u_gc, v_lp, n, 3.0, 0.5) * base * 2.2;
    } else {
        float g = fbm3(v_lp.xz * 6.0 + v_lp.y * 3.0);
        alb *= 0.88 + 0.24 * g;
    }
    float sh = shadowAt(v_wp, n);
    vec3 col = shade(alb, n, v_wp, 0.85, sh, 0.0);
    o0 = vec4(toneMap(applyFog(col, v_wp)), 1.0);
}
"#;

pub const WATER_VS: &str = r#"
uniform mat4 u_vp;
uniform vec3 u_cam;
uniform float u_level;
in vec3 a_pos;
out vec3 v_wp;
void main() {
    vec3 p = vec3(a_pos.x + u_cam.x, u_level, a_pos.z + u_cam.z);
    v_wp = p;
    gl_Position = u_vp * vec4(p, 1.0);
}
"#;

pub const WATER_FS: &str = r#"
in vec3 v_wp;
out vec4 o0;
void main() {
    vec2 p = v_wp.xz;
    float t = u_time;
    float e = 0.35;
    float h0 = fbm3(p * 0.35 + vec2(t * 0.05, t * 0.03)) + fbm3(p * 1.3 - vec2(t * 0.11, -t * 0.07)) * 0.35;
    float hx = fbm3((p + vec2(e, 0.0)) * 0.35 + vec2(t * 0.05, t * 0.03)) + fbm3((p + vec2(e, 0.0)) * 1.3 - vec2(t * 0.11, -t * 0.07)) * 0.35;
    float hz = fbm3((p + vec2(0.0, e)) * 0.35 + vec2(t * 0.05, t * 0.03)) + fbm3((p + vec2(0.0, e)) * 1.3 - vec2(t * 0.11, -t * 0.07)) * 0.35;
    float dist = distance(v_wp, u_cam);
    float amp = mix(0.22, 0.05, smoothstep(20.0, 300.0, dist));
    vec3 n = normalize(vec3((h0 - hx) * amp / e * 2.0, 1.0, (h0 - hz) * amp / e * 2.0));
    vec3 v = normalize(u_cam - v_wp);
    vec3 r = reflect(-v, n);
    r.y = abs(r.y);
    float fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    vec3 refl = skyColor(r, false);
    vec3 deep = vec3(0.012, 0.022, 0.02) * (u_skyAmb + u_lightCol * 0.2);
    vec3 col = mix(deep, refl, fres);
    float sh = shadowAt(v_wp, vec3(0.0, 1.0, 0.0));
    vec3 hl = reflect(-u_lightDir, n);
    col += u_glowCol * pow(max(dot(hl, v), 0.0), 220.0) * 6.0 * sh * (1.0 - u_night * 0.7);
    o0 = vec4(toneMap(applyFog(col, v_wp)), mix(0.82, 0.97, fres));
}
"#;

pub const POINT_VS: &str = r#"
uniform mat4 u_vp;
in vec3 a_pos;
in float a_size;
in vec4 a_col;
out vec4 v_col;
void main() {
    gl_Position = u_vp * vec4(a_pos, 1.0);
    gl_PointSize = clamp(a_size / max(gl_Position.w, 0.2), 1.5, 64.0);
    v_col = a_col;
}
"#;

pub const POINT_FS: &str = r#"
in vec4 v_col;
out vec4 o0;
void main() {
    vec2 p = gl_PointCoord * 2.0 - 1.0;
    float r = dot(p, p);
    if (r > 1.0) discard;
    float a = exp(-r * 2.4) * v_col.a;
    o0 = vec4(v_col.rgb * a, a);
}
"#;

pub const BLOB_VS: &str = r#"
uniform mat4 u_vp;
in vec3 a_pos;
in vec3 a_nrm;
out vec2 v_uv;
void main() {
    v_uv = a_nrm.xy;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}
"#;

pub const BLOB_FS: &str = r#"
uniform float u_strength;
uniform float u_human;
in vec2 v_uv;
out vec4 o0;
void main() {
    float ell = smoothstep(1.0, 0.15, length((v_uv - 0.5) / vec2(0.48, 0.42)));
    float body = smoothstep(1.0, 0.12, length((v_uv - vec2(0.5, 0.40)) / vec2(0.22, 0.32)));
    float head = smoothstep(1.0, 0.15, length((v_uv - vec2(0.5, 0.78)) / vec2(0.12, 0.11)));
    float a = mix(ell, max(body, head), u_human) * u_strength;
    o0 = vec4(mix(vec3(1.0), vec3(0.16, 0.14, 0.12), clamp(a, 0.0, 1.0)), 1.0);
}
"#;

pub const FULL_VS: &str = r#"
out vec2 v_uv;
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    v_uv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

/// Half resolution: ambient occlusion from depth and light shafts toward the sun.
pub const AO_FS: &str = r#"
uniform sampler2D u_depth;
uniform vec2 u_texel;
uniform vec2 u_nf;
uniform vec2 u_proj;
uniform vec3 u_sunScreen;
uniform float u_rays;
uniform float u_aoOn;
in vec2 v_uv;
out vec4 o0;
float lin(float d) {
    float z = d * 2.0 - 1.0;
    return 2.0 * u_nf.x * u_nf.y / (u_nf.y + u_nf.x - z * (u_nf.y - u_nf.x));
}
// Depth is read by integer texel: at half resolution v_uv falls exactly on the
// border between two full-resolution texels, and nearest sampling there picks
// rows inconsistently, which bent the reconstructed normal into horizontal stripes.
ivec2 g_size;
vec3 viewAt(ivec2 t) {
    t = clamp(t, ivec2(0), g_size - 1);
    float z = lin(texelFetch(u_depth, t, 0).r);
    vec2 uv = (vec2(t) + 0.5) / vec2(g_size);
    return vec3((uv * 2.0 - 1.0) / u_proj * z, z);
}
vec3 viewPos(vec2 uv) { return viewAt(ivec2(uv * vec2(g_size))); }
void main() {
    g_size = textureSize(u_depth, 0);
    float ao = 1.0;
    ivec2 c0 = ivec2(gl_FragCoord.xy) * 2;
    float d0 = texelFetch(u_depth, c0, 0).r;
    if (u_aoOn > 0.5 && d0 < 0.99999) {
        vec3 p = viewAt(c0);
        // Per axis, take the neighbour on the same surface (smaller depth step).
        vec3 xr = viewAt(c0 + ivec2(1, 0)) - p;
        vec3 xl = p - viewAt(c0 - ivec2(1, 0));
        vec3 yu = viewAt(c0 + ivec2(0, 1)) - p;
        vec3 yd = p - viewAt(c0 - ivec2(0, 1));
        vec3 dx = abs(xr.z) < abs(xl.z) ? xr : xl;
        vec3 dy = abs(yu.z) < abs(yd.z) ? yu : yd;
        vec3 n = normalize(cross(dx, dy));
        vec2 uv0 = (vec2(c0) + 0.5) / vec2(g_size);
        float radius = 0.55;
        float pr = radius * u_proj.y / p.z * 0.5;
        float occ = 0.0;
        float a0 = hash12(gl_FragCoord.xy) * 6.2832;
        for (int i = 0; i < 10; i++) {
            float fi = float(i);
            float r = (fi + 0.5) / 10.0;
            float a = a0 + fi * 2.399;
            vec2 off = vec2(cos(a), sin(a)) * pr * sqrt(r);
            vec3 q = viewPos(uv0 + off);
            vec3 dv = q - p;
            float l = length(dv);
            float cosv = dot(dv, n) / max(l, 1e-4);
            occ += max(cosv - 0.08, 0.0) * smoothstep(radius * 3.0, radius * 0.4, l);
        }
        ao = clamp(1.0 - occ / 10.0 * 1.9, 0.0, 1.0);
        ao = mix(ao, 1.0, smoothstep(22.0, 60.0, p.z));
    }
    float rays = 0.0;
    if (u_rays > 0.001) {
        vec2 dir = u_sunScreen.xy - v_uv;
        float steps = 28.0;
        vec2 stepv = dir / steps;
        vec2 uv = v_uv + stepv * hash12(gl_FragCoord.xy * 1.7);
        float decay = 1.0;
        for (int i = 0; i < 28; i++) {
            float sky = step(0.99999, texture(u_depth, uv).r);
            rays += sky * decay;
            decay *= 0.955;
            uv += stepv;
        }
        rays = rays / steps * u_rays;
    }
    o0 = vec4(ao, rays, 0.0, 1.0);
}
"#;

pub const COMPOSITE_FS: &str = r#"
uniform sampler2D u_color;
uniform sampler2D u_ao;
uniform vec3 u_rayCol;
uniform float u_time;
in vec2 v_uv;
out vec4 o0;
float h12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}
void main() {
    vec3 c = texture(u_color, v_uv).rgb;
    vec2 ar = texture(u_ao, v_uv).rg;
    c *= mix(0.35, 1.0, ar.r);
    c += u_rayCol * ar.g;
    float luma = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c = mix(vec3(luma), c, 1.06);
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.18);
    vec2 q = v_uv - 0.5;
    c *= mix(1.0, 0.72, smoothstep(0.22, 0.75, dot(q, q) * 1.6));
    c += (h12(gl_FragCoord.xy + fract(u_time) * 97.0) - 0.5) * 0.018;
    o0 = vec4(clamp(c, 0.0, 1.0), 1.0);
}
"#;
