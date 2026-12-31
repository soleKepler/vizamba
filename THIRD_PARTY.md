# Third-party code

Artwork and fonts keep their licences beside their files under `crates/vizamba-app/assets`.

## OKLab colour space

The flowing gradient (`crates/vizamba-app/src/flowfield.wgsl`, `android/app/src/main/java/com/vizamba/app/FlowField.kt`) is
Vizamba's own. It mixes its colours in OKLab by Björn Ottosson, https://bottosson.github.io/posts/oklab/, whose conversion
code is in the public domain (also offered under the MIT licence).
