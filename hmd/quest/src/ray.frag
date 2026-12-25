#version 300 es
precision highp float;

in float across;
in float along;

out vec4 pixel;

const vec3 LIGHT = vec3(0.90, 0.88, 0.82);

void main() {
    float soft_side = 1.0 - smoothstep(0.2, 1.0, abs(across));
    float soft_start = smoothstep(0.03, 0.12, along);
    float weaker_far_away = mix(0.8, 0.15, along);
    pixel = vec4(LIGHT, 1.0) * soft_side * soft_start * weaker_far_away;
}
