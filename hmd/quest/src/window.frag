#version 300 es
precision highp float;

in vec2 in_picture;

uniform sampler2D picture;

out vec4 pixel;

void main() {
    pixel = texture(picture, in_picture);
}
