//! Optional free-camera controls used by the `basic` example.

use bevy::{input::mouse::MouseMotion, prelude::*};

/// Drag the left mouse button to aim all 3D cameras.
pub fn update_camera_look(
    mut motion: MessageReader<MouseMotion>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
) {
    if !mouse.pressed(MouseButton::Left) {
        motion.clear();
        return;
    }
    let delta: Vec2 = motion.read().map(|event| event.delta).sum();
    if delta == Vec2::ZERO {
        return;
    }
    for mut transform in &mut cameras {
        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        transform.rotation = Quat::from_euler(
            EulerRot::YXZ,
            yaw - delta.x * 0.004,
            (pitch - delta.y * 0.004).clamp(-1.57, 1.57),
            0.0,
        );
    }
}

/// Fly forward or backward with W/S at six world units per second.
pub fn update_camera_move(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
) {
    let direction = keys.pressed(KeyCode::KeyW) as i8 - keys.pressed(KeyCode::KeyS) as i8;
    if direction == 0 {
        return;
    }
    for mut transform in &mut cameras {
        let forward = transform.forward();
        transform.translation += forward * (direction as f32 * 6.0 * time.delta_secs());
    }
}
