#version 450

layout(push_constant) uniform Push {
    mat4 picture_from_quad;
    vec4 dot;
    vec4 color;
} push;

layout(set = 0, binding = 0) uniform sampler2D menu;

layout(location = 0) in vec2 place;
layout(location = 0) out vec4 drawn;

const vec3 LIGHT = vec3(0.90, 0.88, 0.82);
const vec3 DARK = vec3(0.0075, 0.0080, 0.0123);

void main() {
    // One plain colour. dot.x says how much of it shows at its left edge, dot.y at its right.
    if (push.color.a > 0.0) {
        drawn = vec4(push.color.rgb, mix(push.dot.x, push.dot.y, place.x));
        return;
    }
    // A piece of the menu's picture. color.r says how much of it shows.
    drawn = texture(menu, place);
    float radius = push.dot.z;
    if (radius <= 0.0) {
        drawn.a *= push.color.r;
        return;
    }
    vec2 apart = (place - push.dot.xy) * vec2(1.0, 1.0 / push.dot.w);
    float far = length(apart);
    float soft = radius * 0.15;
    float ring = 1.0 - smoothstep(radius * 1.45 - soft, radius * 1.45, far);
    float middle = 1.0 - smoothstep(radius - soft, radius, far);
    drawn.rgb = mix(drawn.rgb, DARK, ring);
    drawn.rgb = mix(drawn.rgb, LIGHT, middle);
    drawn.a = max(drawn.a, ring) * push.color.r;
}
