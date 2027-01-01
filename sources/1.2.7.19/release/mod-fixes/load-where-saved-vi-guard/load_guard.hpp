#pragma once
#include <cmath>
#include <cstdint>
namespace lws_guard {
struct Place { float x,y,z; };
constexpr float query_radius = 12.0f;
constexpr uint64_t block_window_ms = 3000u;
constexpr uint32_t block_budget = 1u;
inline bool valid_location(Place p) {
  return std::isfinite(p.x) && std::isfinite(p.y) && std::isfinite(p.z) && !(std::fabs(p.x) < 1.0f && std::fabs(p.y) < 1.0f);
}
inline bool within_radius(Place a, Place b, float radius) {
  if (!valid_location(a) || !valid_location(b) || !std::isfinite(radius) || radius <= 0.0f) return false;
  const double dx = double(a.x)-b.x, dy = double(a.y)-b.y, dz = double(a.z)-b.z;
  return dx*dx+dy*dy+dz*dz <= double(radius)*radius;
}
inline bool can_arm(bool enabled, bool blob_ready, int loading, uint64_t armed, Place respawn, Place saved, float slack) {
  return enabled && blob_ready && loading == 1 && armed == 0 && within_radius(respawn,saved,slack);
}
inline bool window(bool blob_ready, int loading, uint64_t armed, uint64_t now, uint32_t already_blocked) {
  return blob_ready && loading == 1 && armed != 0 && now >= armed && now-armed <= block_window_ms && already_blocked < block_budget;
}
}
