#version 450

layout(push_constant) uniform Push {
    mat4 picture_from_quad;
    vec4 part;
    vec4 alpha;
} push;

layout(set = 0, binding = 0) uniform sampler2D source;

layout(location = 0) in vec2 place;
layout(location = 0) out vec4 drawn;

void main() {
    drawn = texture(source, mix(push.part.xy, push.part.zw, place));
    if (push.alpha.x < 0.5) {
        drawn.a = 1.0;
    } else if (push.alpha.y > 0.5) {
        drawn.rgb *= drawn.a;
    }
}
