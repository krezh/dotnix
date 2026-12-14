vec4 animation(vec2 uv) {
  if (umbriel_sample(vec2(0.5) / umbriel_size).a > 0.0) {
    return umbriel_sample(uv);
  }
  float shown = umbriel_direction > 0.0 ? umbriel_clamped_progress : 1.0 - umbriel_clamped_progress;
  vec2 source = (uv - 0.5) / mix(0.6, 1.0, shown) + 0.5;
  if (any(lessThan(source, vec2(0.0))) || any(greaterThan(source, vec2(1.0)))) {
    return vec4(0.0);
  }
  return umbriel_sample(source) * shown;
}
