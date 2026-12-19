//! One frame, drawn to a file with no window. Used for screenshots, and to
//! check on a machine with no display that a build really draws.

use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use alacritty_terminal::event::Event;

use crate::cli::Cli;
use crate::config::Config;
use crate::font::Fonts;
use crate::glitch::Glitch;
use crate::layout::Layout;
use crate::panel::Panel;
use crate::plant::Plant;
use crate::render::{self, Frame, Renderer};
use crate::runes::transliterate;
use crate::scene::{self, Tab, View};
use crate::session::{Command, Session, Sink, Size};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub fn take(file: &Path, cli: &Cli, config: &Config, command: &Command) -> Result<(), String> {
    let (width, height) = cli.snapshot_size;
    let scale = cli.snapshot_scale.clamp(0.5, 4.0);
    let gpu = render::connect(&render::instance(), None)?;
    let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
    let mut renderer = Renderer::new(gpu.device, gpu.queue, FORMAT);

    let (mut fonts, warning) = Fonts::new(&config.font.family);
    if let Some(w) = warning {
        eprintln!("dysterm: {w}");
    }
    let ss = renderer.supersample(width, height, scale, config.tube.curvature);
    let layout = measure(&mut fonts, config, (width, height), scale, ss);
    renderer.resize(width, height, ss);

    let palette = config.palette()?;
    let (tx, rx) = channel();
    let mut session = Session::spawn(1, command, config, Size::of(&layout), Sink::Channel(tx))
        .map_err(|e| format!("could not start the command: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(cli.snapshot_after);
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Event::PtyWrite(text)) => session.write(text.into_bytes()),
            Ok(Event::Title(title)) => session.title = title,
            Ok(Event::ColorRequest(i, reply)) => session.write(reply(palette.index(i)).into_bytes()),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }

    let still = config.signal.still.unwrap_or(false);
    let mut glitch = Glitch::new(0x5d15);
    let mut now = 0.0;
    let until = cli.snapshot_uptime;
    // Having got there, run on to the next moment something is going wrong.
    while now < until || (until > 0.0 && !still && !glitch.is_live() && now < until + 600.0) {
        now += 1.0 / 60.0;
        glitch.update(now, config.level(), still);
    }

    let (plant, runes) = (Plant::read().line(), transliterate(&session.title));
    let panel = cli.snapshot_panel.then(Panel::default);
    let view = View {
        layout: &layout,
        supersample: ss,
        config,
        palette: &palette,
        focused: true,
        cursor_lit: true,
        still,
        alarm: false,
        ended: false,
        tabs: vec![Tab { title: &session.title, active: true, rang: false }],
        plant: &plant,
        runes: &runes,
        faults: &glitch.labels,
        preedit: "",
        panel: panel.as_ref(),
        link: None,
    };
    let mut quads = Vec::new();
    scene::build(&view, &session.term.lock(), &mut fonts, &mut quads);
    renderer.upload(fonts.take_uploads());

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snapshot"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let bg = palette.background;
    renderer.draw(
        &Frame {
            layout: &layout,
            tube: &config.tube,
            glitch: &glitch,
            now,
            dt: 1.0 / 60.0,
            still,
            focused: true,
            alarm: 0.0,
            quads: Some(&quads),
            background: [bg.r, bg.g, bg.b].map(|v| v as f32 / 255.0),
        },
        &target.create_view(&Default::default()),
    );

    let pixels = read_back(&device, &queue, &target, width, height)?;
    write_png(file, width, height, &pixels).map_err(|e| format!("{}: {e}", file.display()))
}

/// Size the type and lay out the window around it.
pub fn measure(fonts: &mut Fonts, config: &Config, size: (u32, u32), scale: f32, ss: u32) -> Layout {
    // Points to pixels, at the 96 to the inch everything on Linux assumes.
    let px = config.font.size * 4.0 / 3.0 * scale * ss as f32;
    fonts.set_size(px, config.font.line_height, scale * ss as f32);
    let m = fonts.metrics;
    let cell = (m.cell_w / ss as f32, m.cell_h / ss as f32);
    Layout::new((size.0 as f32, size.1 as f32), scale, cell, &config.housing, config.tube.curvature)
}

fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    // Rows in a buffer have to start on a multiple of 256 bytes.
    let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: stride as u64 * height as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| drop(tx.send(r)));
    device.poll(wgpu::PollType::Wait).map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let data = buffer.slice(..).get_mapped_range();
    Ok(data.chunks_exact(stride as usize).flat_map(|row| &row[..width as usize * 4]).copied().collect())
}

fn write_png(file: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let out = std::io::BufWriter::new(std::fs::File::create(file)?);
    let mut encoder = png::Encoder::new(out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(())
}
