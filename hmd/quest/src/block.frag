#version 300 es
precision highp float;

in vec3 position;

uniform vec3 color;

out vec4 pixel;

void main() {
    // How the position changes toward the next pixels gives the direction this side faces.
    vec3 facing = normalize(cross(dFdx(position), dFdy(position)));
    vec3 toward_light = normalize(vec3(0.3, 1.0, 0.5));
    float light = 0.4 + 0.6 * max(dot(facing, toward_light), 0.0);
    pixel = vec4(color * light, 1.0);
}
