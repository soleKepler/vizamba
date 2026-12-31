use crate::accent::second_colour;
use crate::ui::palette::luminance;
use crate::ui::theme::flowfield as g;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::Tree;
use iced::advanced::{layout, Widget};
use iced::{mouse, Background, Border, Color, Length, Rectangle, Size};
use iced_renderer::wgpu::primitive::{Pipeline, Primitive, Renderer as _};
use iced_renderer::wgpu::wgpu;
use std::collections::HashMap;

const SHADER: &str = include_str!("flowfield.wgsl");

/// The bytes of the shader's uniforms: five colours and three rows of numbers, four floats each.
const UNIFORMS: usize = (g::STOPS + 3) * 16;

/// The lightest (under light words) or darkest (under dark words) the gradient may get, so `words` still read on it at
/// `least` to 1. A theme whose own background gives less than that gets its background's brightness: the gradient then
/// only changes the hue there.
pub fn limit(base: Color, words: Color, least: f32) -> f32 {
    let (b, w) = (luminance(base), luminance(words));
    if w > b {
        ((w + 0.05) / least - 0.05).max(b)
    } else {
        ((w + 0.05) * least - 0.05).clamp(0.0, b)
    }
}

/// `c`, moved towards `base` until its brightness is inside `cap`.
fn held(c: Color, base: Color, cap: f32, light: bool) -> Color {
    let inside = |c: Color| if light { luminance(c) >= cap - 0.001 } else { luminance(c) <= cap + 0.001 };
    if inside(c) {
        return c;
    }
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let mid = (low + high) / 2.0;
        if inside(mix(base, c, mid)) {
            low = mid;
        } else {
            high = mid;
        }
    }
    mix(base, c, low)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Color { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: 1.0 }
}

/// The five colours the field runs through: the ground it rests on, `colour`, a dim one, the colour turned a little and
/// a dimmer one again, all held inside `cap`. Two bright bands with dark between them, so that the drift can be seen.
pub fn ramp(colour: Color, base: Color, cap: f32, light: bool) -> [Color; g::STOPS] {
    let turned = second_colour(colour);
    // A little under the cap, so the shading has room to show.
    let under = if light { cap + (1.0 - cap) * (1.0 - g::HEADROOM) } else { cap * g::HEADROOM };
    // `share` is how much of the way from the ground's brightness to the limit's a step may go.
    let ground = luminance(base);
    let room = if light { (under - ground).min(0.0) } else { (under - ground).max(0.0) };
    let near = |c: Color, share: f32| held(c, base, ground + room * share, light);
    [base, near(colour, 1.0), near(colour, g::LOW), near(turned, 1.0), near(colour, g::TAIL)]
}

/// The brightness-as-the-eye-sees-it space (OKLab) the colours are mixed in.
fn oklab(c: Color) -> [f32; 3] {
    let lin = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, gr, b) = (lin(c.r), lin(c.g), lin(c.b));
    let l = (0.412_221_47 * r + 0.536_332_54 * gr + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * gr + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * gr + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

/// `far` gone out to `turn` and back, again and again. A number that only grew would, after days, be too coarse for the
/// shader to draw with.
fn swing(far: f64, turn: f64) -> f32 {
    (turn - (far % (2.0 * turn) - turn).abs()) as f32
}

/// Where the field has drifted to: the time since the program first drew one, at the field's speed.
fn clock(speed: f32) -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let seconds = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64();
    swing(seconds * f64::from(speed), f64::from(g::TURN))
}

/// The gradient, filling the width it is given and the height asked for.
pub struct FlowField {
    /// Which one it is: each keeps its own numbers on the graphics card, and drifts its own way.
    key: u32,
    ramp: [Color; g::STOPS],
    cap: f32,
    light: bool,
    height: f32,
    radius: f32,
    /// From which share of its height it thins out to nothing at the bottom; 1 keeps all of it.
    fade: f32,
    moving: bool,
    speed: f32,
}

/// A gradient of `colour` over `base`, `height` high, never past `cap` in brightness (`limit`).
pub fn flowfield(key: u32, colour: Color, base: Color, cap: f32, height: f32) -> FlowField {
    let light = luminance(base) > 0.5;
    FlowField { key, ramp: ramp(colour, base, cap, light), cap, light, height, radius: 0.0, fade: 1.0, moving: true, speed: g::SPEED }
}

impl FlowField {
    pub fn rounded(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Thins out to nothing from `from` (a share of the height) to the bottom.
    pub fn fading(mut self, from: f32) -> Self {
        self.fade = from;
        self
    }

    /// How fast it drifts.
    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }

    /// Still (Animations off) or drifting.
    pub fn moving(mut self, moving: bool) -> Self {
        self.moving = moving;
        self
    }
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for FlowField {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(self.height))
    }

    fn update(&mut self, _tree: &mut Tree, event: &iced::Event, layout: iced::advanced::Layout<'_>, _cursor: mouse::Cursor, renderer: &iced::Renderer, _clipboard: &mut dyn iced::advanced::Clipboard, shell: &mut iced::advanced::Shell<'_, Message>, viewport: &Rectangle) {
        if !self.moving || matches!(renderer, iced_renderer::fallback::Renderer::Secondary(_)) {
            return;
        }
        if let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            // Only while some of it is on screen.
            if layout.bounds().intersection(viewport).is_some() {
                shell.request_redraw_at(*now + g::FRAME);
            }
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: iced::advanced::Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 || bounds.intersection(viewport).is_none() {
            return;
        }
        match renderer {
            iced_renderer::fallback::Renderer::Primary(gpu) => {
                let field = Field {
                    key: self.key,
                    lab: self.ramp.map(oklab),
                    time: if self.moving { clock(self.speed) } else { g::STILL },
                    cap: self.cap,
                    light: self.light,
                    radius: self.radius,
                    fade: self.fade,
                    grain: g::GRAIN,
                };
                gpu.draw_primitive(bounds, field);
            }
            iced_renderer::fallback::Renderer::Secondary(_) => {
                use iced::advanced::Renderer as _;
                // Still: from the colour at the top to the ground (or to nothing, where it fades) at the bottom.
                let (top, bottom) = (self.ramp[1], if self.fade < 1.0 { Color { a: 0.0, ..self.ramp[0] } } else { self.ramp[0] });
                let down = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, top).add_stop(1.0, bottom);
                renderer.fill_quad(Quad { bounds, border: Border { radius: self.radius.into(), ..Default::default() }, ..Default::default() }, Background::Gradient(down.into()));
            }
        }
    }
}

impl<'a, Message: 'a> From<FlowField> for iced::Element<'a, Message> {
    fn from(field: FlowField) -> Self {
        iced::Element::new(field)
    }
}

#[derive(Debug)]
struct Field {
    key: u32,
    lab: [[f32; 3]; g::STOPS],
    time: f32,
    cap: f32,
    light: bool,
    radius: f32,
    fade: f32,
    /// The speckle's strength (none in the test that looks for lines in the field).
    grain: f32,
}

struct Slot {
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

struct Pipe {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    slots: HashMap<u32, Slot>,
    /// The window's surface takes linear colour and encodes it itself.
    linear: bool,
}

impl Pipeline for Pipe {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flowfield"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("flowfield"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("flowfield"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flowfield"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Pipe { pipeline, layout, slots: HashMap::new(), linear: format.is_srgb() }
    }
}

impl Primitive for Field {
    type Pipeline = Pipe;

    fn prepare(&self, pipe: &mut Pipe, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &iced_renderer::graphics::Viewport) {
        let scale = viewport.scale_factor();
        let (layout, linear) = (&pipe.layout, pipe.linear);
        let slot = pipe.slots.entry(self.key).or_insert_with(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some("flowfield"), size: UNIFORMS as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("flowfield"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
            Slot { buffer, bind }
        });
        let mut numbers = [0.0f32; UNIFORMS / 4];
        for (i, lab) in self.lab.iter().enumerate() {
            numbers[4 * i..4 * i + 3].copy_from_slice(lab);
        }
        let seed = self.key as f32;
        let tail = [
            // shape: width and height in the screen's pixels, the corner, the time
            [bounds.width * scale, bounds.height * scale, self.radius * scale, self.time],
            // look: where it starts to fade, the brightness limit, which side of it, whether the surface is linear
            [self.fade, self.cap, if self.light { -1.0 } else { 1.0 }, if linear { 1.0 } else { 0.0 }],
            // more: its own drift, and the size of a grain
            [seed * g::SEED.0, seed * g::SEED.1, self.grain, scale],
        ];
        for (i, row) in tail.iter().enumerate() {
            let at = 4 * (g::STOPS + i);
            numbers[at..at + 4].copy_from_slice(row);
        }
        let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        queue.write_buffer(&slot.buffer, 0, &bytes);
    }

    fn draw(&self, pipe: &Pipe, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some(slot) = pipe.slots.get(&self.key) {
            pass.set_pipeline(&pipe.pipeline);
            pass.set_bind_group(0, &slot.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palette::{contrast, Style};

    fn colours() -> [Color; 6] {
        [
            Color::from_rgb(1.0, 0.0, 0.0),
            Color::from_rgb(0.0, 1.0, 0.0),
            Color::from_rgb(0.0, 0.0, 1.0),
            Color::from_rgb(1.0, 0.9, 0.2),
            Color::WHITE,
            Color::from_rgb(0.8, 0.34, 0.91),
        ]
    }

    #[test]
    fn the_words_over_it_read_in_every_theme() {
        for id in Style::BUILT_IN {
            for light in [false, true] {
                let t = crate::ui::palette::of(id, light, &Default::default());
                for words in [t.text_primary, t.text_secondary] {
                    // As much as the theme itself gives on its background, up to 4.5.
                    let least = contrast(words, t.bg_base).min(4.5);
                    let cap = limit(t.bg_base, t.text_secondary, 4.5);
                    for colour in colours() {
                        for stop in ramp(colour, t.bg_base, cap, luminance(t.bg_base) > 0.5) {
                            assert!(contrast(words, stop) >= least - 0.1, "{id:?} light={light}: {words:?} on {stop:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn it_still_shows_its_colour_in_the_first_theme() {
        let t = crate::ui::palette::VIZAMBA;
        let cap = limit(t.bg_base, t.text_secondary, 4.5);
        let stops = ramp(Color::from_rgb(0.8, 0.34, 0.91), t.bg_base, cap, false);
        assert!(luminance(stops[1]) > cap * 0.5, "{:?}", stops[1]);
        assert!(stops[1].b > stops[1].g * 1.5);
    }

    #[test]
    fn its_steps_differ_in_brightness_so_the_drift_shows() {
        let t = crate::ui::palette::VIZAMBA;
        let cap = limit(t.bg_base, t.text_secondary, 4.5);
        for colour in colours() {
            let [_, full, low, turned, tail] = ramp(colour, t.bg_base, cap, false).map(luminance);
            assert!(low < full * 0.6 && low < turned * 0.6 && tail < full * 0.4, "{colour:?}: {full} {low} {turned} {tail}");
        }
    }

    #[test]
    fn the_clock_turns_back_instead_of_growing() {
        assert_eq!([swing(0.0, 600.0), swing(599.0, 600.0), swing(601.0, 600.0), swing(1_200.0, 600.0)], [0.0, 599.0, 599.0, 0.0]);
        assert!(swing(5_000_000.0, 600.0) <= 600.0);
    }

    #[test]
    fn the_uniforms_fit_the_shaders() {
        assert_eq!(UNIFORMS, 128);
        assert!(SHADER.contains("ramp: array<vec4<f32>, 5>"));
    }

    fn wait<F: std::future::Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }

    /// Each pixel of `of` averaged with the ones `r` away or nearer.
    fn blur(of: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let mut sum = vec![0.0f64; (w + 1) * (h + 1)];
        for y in 0..h {
            for x in 0..w {
                sum[(y + 1) * (w + 1) + x + 1] = f64::from(of[y * w + x]) + sum[y * (w + 1) + x + 1] + sum[(y + 1) * (w + 1) + x] - sum[y * (w + 1) + x];
            }
        }
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let (l, t, rr, b) = (x.saturating_sub(r), y.saturating_sub(r), (x + r + 1).min(w), (y + r + 1).min(h));
                let at = |x: usize, y: usize| sum[y * (w + 1) + x];
                ((at(rr, b) - at(l, b) - at(rr, t) + at(l, t)) / ((rr - l) * (b - t)) as f64) as f32
            })
            .collect()
    }

    /// The field is smooth everywhere: no thin dark line at any moment. Needs a graphics card:
    /// `cargo test -p vizamba-app no_dark_lines -- --ignored`.
    #[test]
    #[ignore = "needs a graphics card"]
    fn no_dark_lines_in_the_field() {
        let (w, h) = (1280usize, 452usize);
        let instance = wgpu::Instance::default();
        let adapter = wait(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).unwrap();
        let (device, queue) = wait(adapter.request_device(&Default::default())).unwrap();
        let mut pipe = <Pipe as Pipeline>::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
        let size = wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
        let target = device.create_texture(&wgpu::TextureDescriptor { label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        let view = target.create_view(&Default::default());
        let stride = (w * 4).div_ceil(256) * 256;
        let out = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (stride * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let base = Color::BLACK;
        let cap = limit(base, Color::from_rgb8(0x8c, 0x8c, 0x8c), 4.5);
        let lab = ramp(Color::from_rgb(0.80, 0.28, 0.52), base, cap, false).map(oklab);
        let mut lined = Vec::new();
        // The whole range of the clock.
        for k in 0..(g::TURN / 2.0) as usize {
            let field = Field { key: 0, lab, time: 3.0 + k as f32 * 2.0, cap, light: false, radius: 0.0, fade: 1.0, grain: 0.0 };
            let bounds = Rectangle { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
            field.prepare(&mut pipe, &device, &queue, &bounds, &iced_renderer::graphics::Viewport::with_physical_size(Size::new(w as u32, h as u32), 1.0));
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: None, color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None });
                field.draw(&pipe, &mut pass);
            }
            encoder.copy_texture_to_buffer(target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride as u32), rows_per_image: Some(h as u32) } }, size);
            queue.submit([encoder.finish()]);
            out.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let light: Vec<f32> = {
                let data = out.slice(..).get_mapped_range();
                data.chunks(stride).flat_map(|row| row[..w * 4].chunks(4).map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])).collect::<Vec<_>>()).collect()
            };
            out.unmap();
            let (near, around) = (blur(&light, w, h, 1), blur(&light, w, h, 6));
            let dark = (10..h - 10).flat_map(|y| (10..w - 10).map(move |x| y * w + x)).filter(|&i| near[i] - around[i] < -2.0).count();
            if dark > 0 {
                lined.push((3 + 2 * k, dark));
            }
        }
        assert!(lined.is_empty(), "dark lines at (time, pixels): {lined:?}");
    }
}
