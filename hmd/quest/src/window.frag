#version 300 es
precision highp float;

in vec2 spot;

uniform sampler2D new_picture;
uniform sampler2D old_picture;
uniform vec2 size;
uniform float opened;
uniform float changed;
uniform vec4 button;
uniform float lit;
uniform float pushed;
uniform vec3 dots[2];
uniform float pointed_at;
uniform float held;
uniform vec3 spinner;
uniform float spin;

out vec4 pixel;

const vec3 LIGHT = vec3(0.90, 0.88, 0.82);
const vec3 DARK = vec3(0.007, 0.008, 0.012);
const vec3 ACCENT = vec3(0.42, 0.52, 1.00);
const vec3 GLOW = vec3(0.020, 0.024, 0.050);

// The panel in window.svg. Only what is on it changes between screens.
const vec4 PANEL = vec4(140.0, 114.0, 1060.0, 728.0);
const float SLIDE = 14.0;

const float CORNER = 28.0;
const float SHADOW = 44.0;

bool is_inside(vec2 at, vec4 area) {
    return all(greaterThan(at, area.xy)) && all(lessThan(at, area.zw));
}

// How far a point is outside a box around the middle. Less than 0 is inside.
float distance_to_box(vec2 from_middle, vec2 half_size, float corner) {
    vec2 outside = abs(from_middle) - half_size + corner;
    return length(max(outside, 0.0)) + min(max(outside.x, outside.y), 0.0) - corner;
}

// Soft over about one pixel, so edges don't shimmer.
float covers(float distance_outside) {
    return 1.0 - smoothstep(-0.7, 0.7, distance_outside);
}

vec3 look_up(sampler2D picture, vec2 at) {
    return texture(picture, at / size).rgb;
}

// The old screen fades out first, then the new one fades in and slides up a little.
vec3 screen(vec2 at) {
    if (!is_inside(at, PANEL)) {
        return look_up(new_picture, at);
    }
    float leaving = 1.0 - smoothstep(0.0, 0.4, changed);
    float arriving = smoothstep(0.3, 1.0, changed);
    vec2 slid = vec2(at.x, max(at.y - SLIDE * (1.0 - arriving), PANEL.y + 1.0));

    vec3 empty = look_up(new_picture, PANEL.xy + 8.0);
    vec3 color = empty;
    color += (look_up(old_picture, at) - empty) * leaving;
    color += (look_up(new_picture, slid) - empty) * arriving;

    // The bright part of the circle that turns while you wait.
    vec2 from_spinner = at - spinner.xy;
    float behind = fract(atan(from_spinner.y, from_spinner.x) / 6.2832 - spin);
    float ring = covers(abs(length(from_spinner) - spinner.z) - 2.5);
    return mix(color, ACCENT, ring * smoothstep(0.55, 1.0, behind) * arriving * step(1.0, spinner.z));
}

// The button you point at grows and gets brighter. It gives way when you press.
vec3 screen_with_button(vec2 at) {
    vec2 middle = (button.xy + button.zw) / 2.0;
    vec2 half_size = (button.zw - button.xy) / 2.0;
    float growth = 1.0 + 0.03 * lit - 0.05 * pushed;

    float outside_grown = distance_to_box(at - middle, half_size * growth, 0.0);
    float outside_both = distance_to_box(at - middle, half_size * max(growth, 1.0), 0.0);
    if (outside_both > 2.0) {
        return screen(at);
    }
    vec3 color = screen(middle + (at - middle) / growth);
    vec3 brighter = min(color * 1.15 + GLOW, max(color, LIGHT));
    return mix(color, brighter, lit * covers(outside_grown));
}

void main() {
    vec3 color = screen_with_button(spot);

    // A thin lighter edge sets the window apart from a dark room.
    // It gets a little brighter when you point at the window, and brighter still when you hold it.
    float outside = distance_to_box(spot - size / 2.0, size / 2.0, CORNER);
    float edge = 0.10 + 0.08 * pointed_at + 0.42 * held;
    color = mix(color, LIGHT, edge * covers(-2.0 - outside));

    for (int i = 0; i < 2; i++) {
        float from_dot = length(spot - dots[i].xy) - dots[i].z;
        float is_there = step(1.0, dots[i].z);
        color = mix(color, DARK, 0.6 * covers(from_dot - 2.5) * is_there);
        color = mix(color, LIGHT, covers(from_dot) * is_there);
    }

    // The shadow sets it apart from a bright one.
    float window = covers(outside);
    float shadow = 0.45 * pow(clamp(1.0 - outside / SHADOW, 0.0, 1.0), 2.0);
    pixel = vec4(color * window, mix(shadow, 1.0, window)) * opened;
}
