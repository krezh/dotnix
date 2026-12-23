use super::*;

#[test]
fn test_color_from_hex() {
    let color = Color::from_hex("#FF8800").unwrap();
    assert!((color.r - 1.0).abs() < 0.01);
    assert!((color.g - 0.533).abs() < 0.01);
    assert!((color.b - 0.0).abs() < 0.01);

    let color = Color::from_hex("#FFF").unwrap();
    assert!((color.r - 1.0).abs() < 0.01);
    assert!((color.g - 1.0).abs() < 0.01);
    assert!((color.b - 1.0).abs() < 0.01);
}

#[test]
fn test_renderer_creation() {
    let config = RenderConfig::new(
        "#89B4FA",
        "#1E1E2E",
        "#CDD6F4",
        2,
        0,
        0.5,
        "Inter Nerd Font".to_string(),
        18,
        FontWeight::Bold,
    )
    .unwrap();
    let renderer = Renderer::new(1920, 1080, config);
    assert_eq!(renderer.width, 1920);
    assert_eq!(renderer.height, 1080);
}

#[test]
fn dimension_pill_uses_space_below_the_selection() {
    let pill = dimension_label_rect(Rect::new(100, 100, 400, 300), 100.0, 30.0, 1920, 1080);

    assert_eq!(
        pill,
        LabelRect {
            x: 250.0,
            y: 408.0,
            width: 100.0,
            height: 30.0,
        }
    );
}

#[test]
fn dimension_pill_moves_above_a_bottom_edge_selection() {
    let pill = dimension_label_rect(Rect::new(100, 900, 400, 160), 100.0, 30.0, 1920, 1080);

    assert_eq!(pill.y, 862.0);
}

#[test]
fn dimension_pill_stays_inside_the_output() {
    let pill = dimension_label_rect(Rect::new(-200, 0, 100, 1080), 120.0, 30.0, 1920, 1080);

    assert_eq!(pill.x, 8.0);
    assert_eq!(pill.y, 8.0);
}

#[test]
fn selection_hud_hides_only_when_pointer_approaches_it() {
    assert!(selection_hud_pointer_near((960.0, 100.0), 1920));
    assert!(!selection_hud_pointer_near((650.0, 100.0), 1920));
    assert!(!selection_hud_pointer_near((960.0, 123.0), 1920));
}

#[test]
fn selection_hud_proximity_covers_narrow_outputs() {
    assert!(selection_hud_pointer_near((10.0, 40.0), 400));
    assert!(!selection_hud_pointer_near((10.0, 200.0), 400));
}

#[test]
fn mode_palette_intro_scales_from_its_center() {
    fn alpha_bounds(buffer: &[u8], width: usize) -> (usize, usize, usize, usize) {
        let mut left = width;
        let mut top = usize::MAX;
        let mut right = 0;
        let mut bottom = 0;

        for (index, pixel) in buffer.chunks_exact(4).enumerate() {
            if pixel[3] == 0 {
                continue;
            }
            let x = index % width;
            let y = index / width;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }

        (left, top, right, bottom)
    }

    let config = RenderConfig::new(
        "#89B4FA",
        "#1E1E2E",
        "#CDD6F4",
        2,
        0,
        0.5,
        "Inter Nerd Font".to_string(),
        18,
        FontWeight::Bold,
    )
    .unwrap();
    let renderer = Renderer::new(1000, 700, config);
    let style = crate::config::ModeSelectConfig::default()
        .resolve(crate::theme::ThemeName::Catppuccin.palette());
    let keybinds = crate::config::KeybindsConfig::default();
    let mut entering = ImageSurface::create(Format::ARgb32, 1000, 700).unwrap();
    let mut settled = ImageSurface::create(Format::ARgb32, 1000, 700).unwrap();

    let palette = |intro_progress| Overlay::Palette {
        keybinds: &keybinds,
        style: &style,
        is_recording: false,
        supports_window_capture: true,
        replay_status: None,
        replay_configured: false,
        hovered_action: None,
        intro_progress,
    };
    renderer.render(&mut entering, palette(0.0)).unwrap();
    renderer.render(&mut settled, palette(1.0)).unwrap();

    let entering = entering.data().unwrap();
    let settled = settled.data().unwrap();
    let entering_max_alpha = entering.chunks_exact(4).map(|pixel| pixel[3]).max();
    let settled_max_alpha = settled.chunks_exact(4).map(|pixel| pixel[3]).max();
    assert_eq!(entering_max_alpha, settled_max_alpha);

    let entering = alpha_bounds(&entering, 1000);
    let settled = alpha_bounds(&settled, 1000);
    assert!(entering.2 - entering.0 < settled.2 - settled.0);
    assert!(entering.3 - entering.1 < settled.3 - settled.1);
    assert!((entering.0 + entering.2).abs_diff(settled.0 + settled.2) <= 2);
    assert!((entering.1 + entering.3).abs_diff(settled.1 + settled.3) <= 2);
}

#[test]
fn replay_heading_shows_active_app_and_state() {
    use crate::replay::{ReplayStatus, ServiceState};

    // Unavailable when status is None
    let (text, active) = format_replay_heading(None);
    assert_eq!(text, "Replay unavailable");
    assert!(!active);

    // Waiting for target without active app
    let status = ReplayStatus {
        state: ServiceState::WaitingForTarget,
        ..Default::default()
    };
    let (text, active) = format_replay_heading(Some(&status));
    assert_eq!(text, "Replay waiting for target");
    assert!(!active);

    // Waiting for target with active app being probed
    let status = ReplayStatus {
        state: ServiceState::WaitingForTarget,
        target_app: Some("steam_app_default".to_string()),
        target_title: Some("World of Warcraft".to_string()),
        ..Default::default()
    };
    let (text, active) = format_replay_heading(Some(&status));
    assert_eq!(
        text,
        "Replay waiting for target · World of Warcraft (steam_app_default)"
    );
    assert!(!active);

    // Buffering with frames ready
    let status = ReplayStatus {
        state: ServiceState::Buffering,
        target_app: Some("steam_app_default".to_string()),
        target_title: Some("World of Warcraft".to_string()),
        buffered_millis: 15_400,
        buffered_bytes: 5_000_000,
        ..Default::default()
    };
    let (text, active) = format_replay_heading(Some(&status));
    assert_eq!(
        text,
        "Replay ready · 15.4s · World of Warcraft (steam_app_default)"
    );
    assert!(active);

    // Retaining after exit retains frames and identifies the exited app
    let status = ReplayStatus {
        state: ServiceState::RetainingAfterExit,
        target_app: Some("Battle.net".to_string()),
        target_title: Some("Battle.net".to_string()),
        buffered_millis: 30_000,
        buffered_bytes: 10_000_000,
        ..Default::default()
    };
    let (text, active) = format_replay_heading(Some(&status));
    assert_eq!(text, "Replay retained · 30.0s · Battle.net");
    assert!(active);
}

#[test]
fn truncate_to_width_keeps_short_text_and_truncates_overflow() {
    let surface = ImageSurface::create(Format::ARgb32, 400, 100).unwrap();
    let ctx = CairoContext::new(&surface).unwrap();
    ctx.select_font_face(
        "sans-serif",
        cairo::FontSlant::Normal,
        cairo::FontWeight::Normal,
    );
    ctx.set_font_size(12.0);

    let short = "Replay ready · 10.0s · Game";
    let truncated_short = truncate_to_width(&ctx, short, 300.0).unwrap();
    assert_eq!(truncated_short, short);

    let long =
        "Replay ready · 30.0s · Super Long Game Title That Exceeds The Narrow Palette Width By Far";
    let truncated = truncate_to_width(&ctx, long, 150.0).unwrap();
    assert!(truncated.ends_with('…'));
    let measured = ctx.text_extents(&truncated).unwrap().x_advance();
    assert!(measured <= 150.0);
}

#[test]
fn mode_palette_renders_with_active_replay_app() {
    use crate::replay::{ReplayStatus, ServiceState};

    let config = RenderConfig::new(
        "#89B4FA",
        "#1E1E2E",
        "#CDD6F4",
        2,
        0,
        0.5,
        "sans-serif".to_string(),
        16,
        FontWeight::Normal,
    )
    .unwrap();
    let renderer = Renderer::new(1000, 700, config);
    let style = crate::config::ModeSelectConfig::default()
        .resolve(crate::theme::ThemeName::Catppuccin.palette());
    let keybinds = crate::config::KeybindsConfig::default();
    let mut buffer = ImageSurface::create(Format::ARgb32, 1000, 700).unwrap();

    let status = ReplayStatus {
        state: ServiceState::Buffering,
        target_app: Some("steam_app_default".to_string()),
        target_title: Some("World of Warcraft".to_string()),
        buffered_millis: 12_500,
        buffered_bytes: 40_000_000,
        ..Default::default()
    };

    let result = renderer.render(
        &mut buffer,
        Overlay::Palette {
            keybinds: &keybinds,
            style: &style,
            is_recording: false,
            supports_window_capture: true,
            replay_status: Some(&status),
            replay_configured: true,
            hovered_action: None,
            intro_progress: 1.0,
        },
    );
    assert!(result.is_ok());
    assert!(buffer.data().unwrap().iter().any(|&byte| byte != 0));
}

#[test]
fn reused_surface_restores_the_selection_and_preserves_row_padding() {
    let renderer = Renderer::new(32, 24, RenderConfig::default());
    let stride = 32 * 4 + 16;
    let mut surface = ImageSurface::create_for_data(
        vec![0x5a; stride * 24],
        Format::ARgb32,
        32,
        24,
        stride as i32,
    )
    .unwrap();
    let mut pixels = vec![0x5a; 131 * 24];
    for row in pixels.chunks_exact_mut(131) {
        for pixel in row[..128].as_chunks_mut::<4>().0 {
            *pixel = [255, 0, 0, 0];
        }
    }
    let image = CapturedImage::new(
        pixels,
        32,
        24,
        131,
        crate::capture::buffer::PixelFormat::Xbgr8888,
    )
    .unwrap();
    let dimmed = crate::render::dim_argb(&image, 0.5);
    let selection = Selection::from_rect(Rect::new(-4, 4, 20, 16));
    let hud = SelectionHud {
        purpose: SelectionPurpose::Screenshot,
        to_clipboard: false,
        visible: false,
    };
    let frozen = FrozenFrame {
        image: &image,
        dimmed: Some(&dimmed),
    };
    let inside = 12 * stride + 4 * 4;
    let outside = 12 * stride + 26 * 4;
    for frame in [
        Some(frozen),
        Some(FrozenFrame {
            dimmed: None,
            ..frozen
        }),
        None,
    ] {
        renderer
            .render(
                &mut surface,
                Overlay::Selection {
                    selection: &selection,
                    frozen: frame,
                    hud,
                },
            )
            .unwrap();
        let slot = surface.data().unwrap();
        if let Some(frame) = frame {
            assert_eq!(&slot[inside..inside + 4], &[0, 0, 255, 255]);
            let channel = if frame.dimmed.is_some() { 128 } else { 127 };
            assert_eq!(&slot[outside..outside + 4], &[0, 0, channel, 255]);
        } else {
            assert_eq!(&slot[inside..inside + 4], &[0; 4]);
            assert_eq!(&slot[outside..outside + 4], &[0, 0, 0, 128]);
        }
        for row in slot.chunks_exact(stride) {
            assert_eq!(&row[32 * 4..], &[0x5a; 16]);
        }
    }
}

#[test]
fn renderer_rejects_stale_size_and_incompatible_pixel_format() {
    let mut surface = ImageSurface::create(Format::ARgb32, 64, 64).unwrap();
    let mut renderer = Renderer::new(1920, 1080, RenderConfig::default());
    let hud = SelectionHud {
        purpose: SelectionPurpose::Screenshot,
        to_clipboard: false,
        visible: false,
    };
    let selection = Selection::new();
    let overlay = || Overlay::Selection {
        selection: &selection,
        frozen: None,
        hud,
    };
    assert!(renderer.render(&mut surface, overlay()).is_err());
    renderer.resize(64, 64);
    let mut alpha = ImageSurface::create(Format::A8, 64, 64).unwrap();
    assert!(renderer.render(&mut alpha, overlay()).is_err());
    renderer.render(&mut surface, overlay()).unwrap();
}

#[test]
fn a_rounded_selection_leaves_its_corners_dimmed() {
    let config = RenderConfig {
        border_radius: 16,
        ..RenderConfig::default()
    };
    let renderer = Renderer::new(64, 64, config);
    let image = CapturedImage::new(
        [0, 0, 255, 255].repeat(64 * 64),
        64,
        64,
        256,
        crate::capture::buffer::PixelFormat::Argb8888,
    )
    .unwrap();
    let dimmed = crate::render::dim_argb(&image, 0.5);
    let selection = Selection::from_rect(Rect::new(10, 10, 44, 44));
    let hud = SelectionHud {
        purpose: SelectionPurpose::Screenshot,
        to_clipboard: false,
        visible: false,
    };
    for dimmed in [Some(&dimmed), None] {
        let mut surface = ImageSurface::create(Format::ARgb32, 64, 64).unwrap();
        renderer
            .render(
                &mut surface,
                Overlay::Selection {
                    selection: &selection,
                    frozen: Some(FrozenFrame {
                        image: &image,
                        dimmed,
                    }),
                    hud,
                },
            )
            .unwrap();
        let stride = surface.stride() as usize;
        let slot = surface.data().unwrap();
        let red = |x: usize, y: usize| slot[y * stride + x * 4 + 2];
        for (x, y) in [(11, 11), (52, 11), (11, 52), (52, 52)] {
            assert!((126..=128).contains(&red(x, y)), "{x},{y}: {}", red(x, y));
        }
        assert_eq!(red(32, 16), 255);
    }
}
