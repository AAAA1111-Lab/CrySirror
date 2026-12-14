// SPDX-License-Identifier: MPL-2.0
// Query a sphere against one triangle or ConvexVerticesShape in
// local coordinates. Entry points relative to BCAS20097 HavokWwsSpherecast.
// Input: id, player radius, shell thickness, local centre xyz, vertex
// count and xyz triples followed by the requested sweep delta. Record
// signed starts, or for separated spheres the first moving collector.
// No broadphase, full world or game data in this harness.
#include <limits>
#define ND_START 0x1698
#define ND_END 0x125e0
#define ND_STOP 0x20000
#define ND_INSTRUCTIONS_LIMIT 0x125e0
#define ND_TILE_MAIN
static bool intercept();
#define ND_SPU_INTERCEPT intercept
#include "nd_spu_brightpass_fixture.cpp"

static bool visited, reported, swept;
static V contact;
static bool intercept() {
  switch (pc) {
  case 0x125d8: // Shape data already resident, replace cache fetch.
    r[3] = r[4];
    pc = r[0].w[0] - 0x4000;
    return true;
  case 0x3df8:
  case 0x8ac0:
    visited = true;
    break;
  case 0x4234: // start collector callback
    reported = true;
    contact = mem(r[4].w[0] + 16);
    pc = 0x4238;
    return true;
  case 0x42fc: // within the early-out threshold
  case 0x462c: // iterative moving collector
    swept = true;
    if (!reported)
      contact = mem(r[4].w[0] + 16);
    pc = ND_STOP;
    return true;
  }
  return false;
}
static void reset() {
  std::fill(std::begin(r), std::end(r), V{});
  for (int i = 0x20000; i < 0x40000; i += 16)
    mem(i) = V{};
  r[0] = spl(0x4000 + ND_STOP);
  r[1] = spl(0x3e000);
}
static void word(U a, U x) { mem(a).w[a / 4 % 4] = x; }
static bool accepts(U query, U target) {
  reset();
  r[3] = spl(0x20000);
  r[4] = spl(query);
  r[5] = spl(target);
  run(0x4a00);
  return pc == ND_STOP && r[3].w[0] != 0;
}
// The two shape dispatch slots reached through the original 0x5880
// initialization. Addresses stored in local store include the 0x4000 base.
static void dispatch(U type, U a, U b, U c) {
  U t = 0x18580 + 64 * type;
  word(t, a + 0x4000);
  word(t + 4, b + 0x4000);
  word(t + 16, c + 0x4000);
}
// 1904..1928 appends; on overflow 1b40..1bc0 compares with the
// largest signed separation, replacing it only for a closer point.
static bool starts() {
  reset();
  constexpr U pair = 0x20000, col = 0x20100, data = 0x20200, a = 0x21000,
              b = 0x21100;
  word(pair + 32, a);
  word(pair + 36, b);
  word(a, a + 64);
  word(b, b + 64);
  word(a + 76, 1);
  word(b + 76, 6);
  word(col + 16, data);
  word(col + 32, data);
  word(col + 48, 5);
  mem(0x4000 + 0x136e0) = V{};
  for (float gap : {-1.f, -3.f, -2.f, -4.f, -5.f, -6.f, -.5f, -1.f}) {
    r[0] = spl(0x4000 + ND_STOP);
    r[1] = spl(0x3e000);
    r[3] = spl(pair);
    r[4] = spl(col);
    set(pair + 28, gap);
    run(0x17d8);
    if (pc != ND_STOP)
      return false;
  }
  if (mem(col + 64).w[0] != 5)
    return false;
  float expected[] = {-6, -3, -2, -4, -5};
  for (U i = 0; i < 5; i++)
    if (f(mem(data + 48 * i + 16).w[3]) != expected[i])
      return false;
  return true;
}
int main(int argc, char **argv) {
  if (argc != 2)
    return 2;
  init();
  FILE *h = fopen(argv[1], "rb");
  if (!h)
    return 2;
  unsigned char tmp[4];
  for (U a = 0x4000; a < 0x4000 + 0x135c0; a += 4) {
    if (fread(tmp, 1, 4, h) != 4)
      return 2;
    word(a, U(tmp[0]) << 24 | U(tmp[1]) << 16 | U(tmp[2]) << 8 | tmp[3]);
  }
  fclose(h);
  if (!accepts(0x8001001a, 0x20013) || accepts(0x8001001a, 0x10013) ||
      accepts(0x8001001a, 0x20012) || accepts(0x8401001a, 0x4020013))
    return 3;
  if (!starts())
    return 6;
  dispatch(1, 0x8500, 0x8510, 0x84f8);
  dispatch(6, 0x7c30, 0x79f0, 0x7920);
  constexpr U a = 0x20000, b = 0x20100, ball = 0x20200, hull = 0x20300,
              pose = 0x20400, other = 0x20500, input = 0x20600, table = 0x20700,
              collector = 0x20a00, settings = 0x20b00, vertices = 0x22000;
  int id;
  while (scanf("%d", &id) == 1) {
    reset();
    float radius, shell, p[3];
    U n;
    if (scanf("%f %f %f %f %f %u", &radius, &shell, p, p + 1, p + 2, &n) != 6 ||
        n < 3 || n > 256)
      return 4;
    const U blocks = (n + 3) / 4;
    word(a, ball);
    word(b, hull);
    word(a + 32, pose);
    word(b + 32, other);
    word(ball + 12, 1);
    word(hull + 12, n == 3 ? 3 : 6);
    set(ball + 16, radius);
    set(hull + 16, shell);
    for (U j = 0; j < 3; j++) {
      set(pose + 20 * j, 1);
      set(other + 20 * j, 1);
      set(pose + 48 + 4 * j, p[j]);
    }
    for (U i = 0; i < blocks * 4; i++)
      for (U k = 0; k < 3; k++) {
        float value = f(mem(vertices + k * 16).w[0]);
        if (i < n && scanf("%f", &value) != 1)
          return 4;
        set(vertices + i / 4 * 48 + k * 16 + (i % 4) * 4, value);
      }
    if (n == 3) {
      for (U j = 0; j < 3; j++)
        for (U k = 0; k < 3; k++)
          set(hull + 32 + j * 16 + k * 4, f(mem(vertices + k * 16).w[j]));
    } else {
      word(hull + 64, vertices);
      word(hull + 68, blocks);
      word(hull + 72, 0xc0000000 | blocks);
      word(hull + 76, n);
    }
    word(input + 16, table);
    word(table + 256, 0x4000 + (n == 3 ? 0x3df8 : 0x8ac0)); // 3dc0/3d88.
    set(input + 32, std::numeric_limits<float>::epsilon());
    set(input + 160, std::numeric_limits<float>::epsilon());
    word(input + 168, settings);
    set(collector + 4, 1);
    r[3] = spl(a);
    r[4] = spl(b);
    r[5] = spl(input);
    r[6] = r[7] = spl(collector);
    visited = reported = swept = false;
    float vx, vy, vz;
    if (scanf("%f %f %f", &vx, &vy, &vz) != 3)
      return 9;
    set(input + 144, vx);
    set(input + 148, vy);
    set(input + 152, vz);

    set(input + 164, std::sqrt(vx * vx + vy * vy + vz * vz));
    // Isolated world constructor slices checked in replay_nd_player_overlap.
    set(settings, 0.01f);
    word(settings + 4, 20);
    contact = V{};
    run(0x3fd8);
    if (!visited || pc != ND_STOP)
      return 5;
    printf("%d %d %d", id, int(reported), int(swept));
    for (U x : contact.w)
      printf(" %.9g", f(x));
    puts("");
  }
  return 0;
}
