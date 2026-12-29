use super::{KeyframeTrack, TransformKey, even_up, wrapped};

pub fn filters(
    keys: &KeyframeTrack<TransformKey>,
    size: (i32, i32),
    target: (i32, i32),
    time: &str,
) -> Vec<String> {
    let (tw, th) = (f64::from(target.0), f64::from(target.1));
    let (sw, sh) = (f64::from(size.0), f64::from(size.1));
    let fit = (tw / sw).min(th / sh);
    let (base_width, base_height) = (sw * fit, sh * fit);
    let scale = keys.expression(|k| k.scale, time);
    let mut parts = vec![format!(
        "scale=w='max(2,2*round({}*({scale})/2))':h='max(2,2*round({}*({scale})/2))':eval=frame",
        wrapped(base_width),
        wrapped(base_height)
    )];

    let most = |pick: fn(&TransformKey) -> f64| keys.iter().map(pick).fold(f64::MIN, f64::max);
    let top = most(|k| k.scale);
    let turns = keys.iter().any(|k| k.angle != 0.0);
    let (mut width, mut height) = (base_width * top, base_height * top);
    if turns {
        width = (width * width + height * height).sqrt();
        height = width;
    }
    let box_width = even_up(width.max(tw * (1.0 + 2.0 * most(|k| k.offset_x.abs())))) + 2;
    let box_height = even_up(height.max(th * (1.0 + 2.0 * most(|k| k.offset_y.abs())))) + 2;
    parts.push(format!(
        "pad=w={box_width}:h={box_height}:x='(ow-iw)/2':y='(oh-ih)/2':eval=frame"
    ));
    if turns {
        parts.push(format!(
            "rotate=a='({})*PI/180':ow={box_width}:oh={box_height}:c=black",
            keys.expression(|k| k.angle, time)
        ));
    }
    parts.push(format!(
        "crop=w={}:h={}:x='{}-({})*{}':y='{}-({})*{}'",
        target.0,
        target.1,
        wrapped(f64::from(box_width - target.0) / 2.0),
        keys.expression(|k| k.offset_x, time),
        target.0,
        wrapped(f64::from(box_height - target.1) / 2.0),
        keys.expression(|k| k.offset_y, time),
        target.1
    ));
    parts
}
