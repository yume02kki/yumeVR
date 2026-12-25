#version 450

// Squeezes one eye's drawn picture into the smaller frame that is sent. The middle keeps every
// pixel and the edges lose some. yume_common's Squeeze has the same sums and explains them.

layout(push_constant) uniform Push {
    // first edge, middle, middle scale, edge scale
    vec4 across;
    vec4 down;
    // This eye's part of the drawn picture: left, top, width, height.
    vec4 part;
} push;

layout(set = 0, binding = 0) uniform sampler2D drawn;

layout(location = 0) in vec2 place;
layout(location = 0) out vec4 sent;

float unsqueezed(float at, vec4 squeeze) {
    float first_edge = squeeze.x * squeeze.w;
    float middle_end = first_edge + squeeze.y * squeeze.z;
    if (at < first_edge) {
        return at / squeeze.w;
    }
    if (at < middle_end) {
        return squeeze.x + (at - first_edge) / squeeze.z;
    }
    return squeeze.x + squeeze.y + (at - middle_end) / squeeze.w;
}

vec4 drawn_at(vec2 at) {
    at = clamp(at, 0.0, 1.0);
    vec2 from = vec2(unsqueezed(at.x, push.across), unsqueezed(at.y, push.down));
    return texture(drawn, push.part.xy + from * push.part.zw);
}

void main() {
    // At the edges one sent pixel covers more than two drawn ones. Four looks, spread over the
    // sent pixel, keep thin lines there from flickering.
    vec2 quarter = 0.25 * vec2(dFdx(place.x), dFdy(place.y));
    sent = 0.25 * (drawn_at(place + vec2(-quarter.x, -quarter.y))
        + drawn_at(place + vec2(quarter.x, -quarter.y))
        + drawn_at(place + vec2(-quarter.x, quarter.y))
        + drawn_at(place + quarter));
}
