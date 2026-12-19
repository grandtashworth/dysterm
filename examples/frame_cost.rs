//! How long a frame takes, drawn off screen: `cargo run --example frame_cost`.

use std::time::Instant;

use dysterm::config::Config;
use dysterm::font::Fonts;
use dysterm::glitch::Glitch;
use dysterm::render::{self, Frame, Renderer};
use dysterm::snapshot::measure;

const FRAMES: u32 = 300;

fn main() {
    let gpu = render::connect(&render::instance(), None).expect("a graphics device");
    println!("{}", gpu.adapter.get_info().name);
    let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(gpu.device, gpu.queue, format);
    let config = Config::default();
    let (mut fonts, _) = Fonts::new("");
    let glitch = Glitch::new(1);

    for (width, height) in [(1080, 700), (1920, 1080), (3840, 2160)] {
        let ss = renderer.supersample(width, height, 1.0, config.tube.curvature);
        let layout = measure(&mut fonts, &config, (width, height), 1.0, ss);
        renderer.resize(width, height, ss);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let start = Instant::now();
        for i in 0..FRAMES {
            let frame = Frame {
                layout: &layout,
                tube: &config.tube,
                glitch: &glitch,
                now: i as f64 / 30.0,
                dt: 1.0 / 30.0,
                still: false,
                focused: true,
                alarm: 0.0,
                quads: (i == 0).then_some(&[]),
                background: [0.0; 3],
            };
            renderer.draw(&frame, &view);
            // Wait for each, so the figure is work done and not work queued.
            device.poll(wgpu::PollType::Wait).expect("the device to answer");
        }
        let each = start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64;
        println!("{width}x{height}: {each:.2} ms a frame, {:.0}% of the card at 30 a second", each * 3.0);
    }
    drop(queue);
}
