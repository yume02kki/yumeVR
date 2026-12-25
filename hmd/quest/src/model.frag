#version 300 es
precision highp float;

in vec3 position;
in vec3 normal;
in vec2 spot;

uniform vec3 eye;
uniform sampler2D picture;

out vec4 pixel;

const vec3 LAMP = vec3(0.3, 0.9, 0.3);

void main() {
    vec3 out_of_surface = normalize(normal);
    vec3 to_eye = normalize(eye - position);
    vec3 to_lamp = normalize(LAMP);

    // Light comes from above, and a little from everywhere, like in most rooms.
    float light = 0.45 + 0.55 * (0.5 + 0.5 * dot(out_of_surface, to_lamp));
    float gloss = pow(max(dot(out_of_surface, normalize(to_lamp + to_eye)), 0.0), 24.0);

    vec3 color = texture(picture, spot).rgb * light + 0.05 * gloss;
    pixel = vec4(min(color, 0.92), 1.0);
}
