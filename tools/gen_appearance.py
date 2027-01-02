#!/usr/bin/env python3
"""T-ART-10 分層妝扮素材生成器（程序繪製，PIL，4x supersample 後縮小）。

統一頭身比規格（2.5 頭身）：
  畫布 120x160、頭頂 y≈0、下巴/頸 y64、肩 y72、胯 y108、腳底 y160，
  頭高 64±4。所有分層同畫布、腳底對齊，可直接 alpha 疊合。

現行 8 角色 idle 頸部收窄法量測（下巴 y 估計，T-ART-10 子任務 B 記錄）：
  char0=64, char1=63, char2=79(鬍鬚干擾), char3=76,
  char4=85(機器人), char5=75, char6=83, char7=54(雙馬尾干擾)
  → 頭身比不一致屬實；本生成器的分層身體一律對齊 y64 規格。
  tools/check_assets.py 內建同一量測（平滑後寬度最小值）持續把關。

分層與 tint 約定（皆乘法 tint：out = sprite_rgb * tint_rgb / 255）：
  body     膚色以淺灰白繪製供 tint，五官/陰影保留深色線，穿素色內著。
  hair     灰階供 tint。  clothing 灰階供 tint。  hat 灰階供 tint。
  held     自然色（木棍/弓/扳手），不 tint。
姿勢覆蓋：
  body     front/side/back × idle/walk1/walk2/work/carry/talk
           （side 朝右；back 只有 idle/walk1/walk2/work，
             carry/talk 從背面不可見，fallback 用 back idle/walk）
  clothing 與 body 相同姿勢組（袖子跟隨手臂座標，逐姿勢生成）
  hair/hat 頭部在所有姿勢位置固定 → 只出 idle 一組，各姿勢共用
  held     front/side × 六姿勢（跟隨右手/近側手位置）
  none（hat/held）出 1px alpha=1 佔位圖，讓 key 完整且不觸發
           check_assets「全透明」error；遊戲端亦可直接略過 none。
命名 app_{layer}_{style}_{dir}_{pose}.png；JS key 去掉 app_ 與 .png。

輸出：
  client/assets/app_*.png
  ~/workspace/your_files/nuwa-appearance-png/app_*.png（供手動上傳備份）
  web/assets-js/appearance-sprites.js（const APPEARANCE_SPRITES={...}）
  ~/workspace/your_files/nuwa-appearance-sheet.png（妝扮總表＋頭身比對照）
用法：python3 tools/gen_appearance.py   （可重跑，deterministic）
"""
import base64, hashlib, io, json, math, pathlib, random
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT_DIRS = [ROOT / 'client/assets',
            pathlib.Path.home() / 'workspace/your_files/nuwa-appearance-png']
JS_OUT = ROOT / 'web/assets-js/appearance-sprites.js'
SHEET_OUT = pathlib.Path.home() / 'workspace/your_files/nuwa-appearance-sheet.png'

W, H, S = 120, 160, 4                      # 畫布與 supersample 倍率
OUT = (74, 52, 38, 255)                    # 深棕描邊（washi 水彩感）
SKIN = (243, 241, 237, 255)                # 淺灰白膚色（供 tint）
SKIN_SH = (206, 201, 193, 255)
INNER = (178, 178, 178, 255)               # 素色內著
INNER_SH = (148, 148, 148, 255)
PANTS = (152, 152, 152, 255)
SHOE = (112, 106, 100, 255)
GRAY = (224, 224, 224, 255)                # hair/clothing/hat 灰階基底
GRAY_SH = (172, 172, 172, 255)
GRAY_DK = (122, 122, 122, 255)
GRAY_HI = (248, 248, 248, 255)

DIRS = ['front', 'side', 'back']
POSES = ['idle', 'walk1', 'walk2', 'work', 'carry', 'talk']
BACK_POSES = ['idle', 'walk1', 'walk2', 'work']   # carry/talk fallback
HAIR_STYLES = ['short', 'long', 'ponytail', 'bun', 'mohawk', 'bald']
CLOTH_STYLES = ['tunic', 'jacket', 'vest', 'robe']
HAT_STYLES = ['cap', 'hood', 'goggles', 'none']
HELD_STYLES = ['club', 'bow', 'wrench', 'none']

def mirror(pts): return [(W - x, y) for x, y in pts]

# 共用姿勢座標：body / clothing 袖子 / held 手位全部引用同一份，保證對齊。
# front/back：armL/armR = [肩, 肘, 手]，legL/legR = [胯, 膝, 踝]
FRONT_POSES = {
    'idle':  dict(armL=[(40, 78), (33, 95), (34, 112)], legL=[(50, 108), (49, 132), (50, 151)]),
    'walk1': dict(armL=[(40, 78), (30, 92), (28, 106)], legL=[(50, 108), (44, 130), (40, 151)],
                  armR=[(80, 78), (88, 94), (90, 108)], legR=[(70, 108), (77, 126), (81, 141)]),
    'work':  dict(armL=[(40, 78), (31, 96), (46, 109)], legL=[(50, 108), (46, 132), (44, 151)]),
    'carry': dict(armL=[(40, 78), (31, 94), (44, 101)], legL=[(50, 108), (47, 132), (46, 151)],
                  legR=[(70, 108), (74, 130), (77, 147)]),
    'talk':  dict(armL=[(40, 78), (33, 95), (34, 112)], legL=[(50, 108), (49, 132), (50, 151)],
                  armR=[(80, 78), (91, 95), (93, 78)]),
}
FRONT_POSES['walk2'] = dict(
    armL=mirror(FRONT_POSES['walk1']['armR']), armR=mirror(FRONT_POSES['walk1']['armL']),
    legL=mirror(FRONT_POSES['walk1']['legR']), legR=mirror(FRONT_POSES['walk1']['legL']))
for _p in FRONT_POSES.values():
    _p.setdefault('armR', mirror(_p['armL']))
    _p.setdefault('legR', mirror(_p['legL']))

# side（朝右）：armN/armF = 近/遠側手臂，legN/legF = 近/遠側腿
SIDE_POSES = {
    'idle':  dict(armN=[(60, 78), (63, 96), (63, 112)], armF=[(53, 78), (51, 96), (52, 110)],
                  legN=[(63, 108), (64, 132), (65, 151)], legF=[(53, 108), (51, 132), (51, 151)]),
    'walk1': dict(armN=[(60, 78), (72, 92), (81, 104)], armF=[(53, 78), (43, 94), (39, 106)],
                  legN=[(63, 108), (77, 128), (85, 151)], legF=[(53, 108), (43, 126), (33, 143)]),
    'walk2': dict(armN=[(60, 78), (48, 94), (43, 107)], armF=[(53, 78), (66, 92), (76, 103)],
                  legN=[(63, 108), (50, 128), (41, 151)], legF=[(53, 108), (68, 124), (79, 141)]),
    'work':  dict(armN=[(60, 78), (75, 94), (87, 104)], armF=[(53, 78), (66, 98), (79, 110)],
                  legN=[(63, 108), (68, 132), (72, 151)], legF=[(53, 108), (48, 132), (45, 151)]),
    'carry': dict(armN=[(60, 78), (75, 90), (85, 94)], armF=[(53, 78), (66, 96), (77, 100)],
                  legN=[(63, 108), (70, 130), (74, 151)], legF=[(53, 108), (47, 130), (43, 147)]),
    'talk':  dict(armN=[(60, 78), (77, 88), (87, 75)], armF=[(53, 78), (51, 96), (52, 110)],
                  legN=[(63, 108), (64, 132), (65, 151)], legF=[(53, 108), (51, 132), (51, 151)]),
}

def smooth_closed(pts, samples=6):
    """Catmull-Rom 閉合曲線取樣，讓多邊形輪廓圓潤。"""
    out, n = [], len(pts)
    for i in range(n):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]
        for j in range(samples):
            t = j / samples; t2, t3 = t * t, t * t * t
            out.append(tuple(0.5 * ((2 * p1[k]) + (-p0[k] + p2[k]) * t +
                             (2 * p0[k] - 5 * p1[k] + 4 * p2[k] - p3[k]) * t2 +
                             (-p0[k] + 3 * p1[k] - 3 * p2[k] + p3[k]) * t3) for k in (0, 1)))
    return out

def head_front_pts():
    """front/back 頭形：頭頂 y≈1、下巴 y64、寬 62，下顎收窄。"""
    pts = []
    for deg in range(0, 360, 6):
        a = math.radians(deg)
        xoff = 31 * math.cos(a)
        if math.sin(a) > 0: xoff *= 1 - 0.28 * math.sin(a) ** 3
        pts.append((60 + xoff, 32.5 + 31.5 * math.sin(a)))
    return pts

HEAD_SIDE_PTS = [(38, 20), (48, 5), (67, 1), (81, 9), (87, 23), (85, 33),
                 (90, 40), (84, 45), (85, 51), (82, 58), (71, 64), (57, 63),
                 (44, 56), (35, 42), (34, 28)]

class Canvas:
    """4x supersample 畫布；座標一律用最終 120x160 座標系。"""
    def __init__(self):
        self.img = Image.new('RGBA', (W * S, H * S), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.img)
    @staticmethod
    def _p(pts): return [(x * S, y * S) for x, y in pts]
    @staticmethod
    def _b(box): return [v * S for v in box]
    def poly(self, pts, fill, outline=OUT, width=2.0):
        self.d.polygon(self._p(pts), fill=fill)
        if outline:
            self.d.line(self._p(pts + pts[:1]), fill=outline,
                        width=int(width * S), joint='curve')
    def ellipse(self, box, fill, outline=OUT, width=2.0):
        self.d.ellipse(self._b(box), fill=fill, outline=outline,
                       width=int(width * S) if outline else 1)
    def line(self, pts, fill=OUT, width=2.0):
        self.d.line(self._p(pts), fill=fill, width=int(width * S), joint='curve')
    def arc(self, box, start, end, fill=OUT, width=2.0):
        self.d.arc(self._b(box), start, end, fill=fill, width=int(width * S))
    def limb(self, pts, width, fill, outline=OUT):
        """粗線肢體：先描邊色加寬、再填色，關節圓頭。"""
        if outline:
            self.line(pts, outline, width + 3.6)
            for x, y in (pts[0], pts[-1]):
                r = (width + 3.6) / 2
                self.d.ellipse(self._b([x - r, y - r, x + r, y + r]), fill=outline)
        self.line(pts, fill, width)
        for x, y in (pts[0], pts[-1]):
            r = width / 2
            self.d.ellipse(self._b([x - r, y - r, x + r, y + r]), fill=fill)
    def erase_poly(self, pts):
        self.d.polygon(self._p(pts), fill=(0, 0, 0, 0))
    def erase_ellipse(self, box):
        self.d.ellipse(self._b(box), fill=(0, 0, 0, 0))
    def finish(self, key):
        """washi 水彩質感：低頻噪點乘法疊加（只動不透明區）後縮小。"""
        seed = int(hashlib.md5(key.encode()).hexdigest()[:8], 16)
        rng = random.Random(seed)
        noise = Image.new('L', (30, 40))
        noise.putdata([rng.randint(226, 255) for _ in range(30 * 40)])
        noise = noise.resize((W * S, H * S), Image.BILINEAR)
        import PIL.ImageChops as C
        r, g, b, a = self.img.split()
        def apply(ch):
            return C.multiply(ch, noise)
        self.img = Image.merge('RGBA', (apply(r), apply(g), apply(b), a))
        return self.img.resize((W, H), Image.LANCZOS)

# ---------------------------------------------------------------- body
def draw_face(c, pose):
    for ex in (46.5, 73.5):                       # 眼
        c.ellipse([ex - 3.6, 37, ex + 3.6, 47], (52, 40, 34, 255), outline=None)
        c.ellipse([ex - 1.4, 38.5, ex + 1.2, 42], (255, 255, 255, 255), outline=None)
    c.arc([40, 30, 53, 39], 200, 335, OUT, 2.2)   # 眉
    c.arc([67, 30, 80, 39], 205, 340, OUT, 2.2)
    c.line([(61, 46), (59, 51), (61.5, 52)], (150, 138, 128, 255), 1.6)  # 鼻
    if pose == 'talk':
        c.ellipse([55, 53, 65, 61], (120, 62, 54, 255))
    elif pose == 'work':
        c.line([(55, 57), (65, 57)], OUT, 2.0)
    else:
        c.arc([53, 50, 67, 60], 15, 165, OUT, 2.0)
    for bx in (38, 82):                           # 腮紅（淡，tint 後仍柔和）
        c.ellipse([bx - 5, 48, bx + 5, 54], (238, 208, 200, 160), outline=None)

def shoe_front(c, ankle):
    x, y = ankle
    c.ellipse([x - 10, y - 2, x + 11, min(y + 9, 159.5)], SHOE)
    c.line([(x - 10, min(y + 5, 157)), (x + 11, min(y + 5, 157))], OUT, 1.4)

def shoe_side(c, ankle):
    x, y = ankle
    c.poly(smooth_closed([(x - 7, y - 3), (x + 6, y - 3), (x + 14, y + 3),
                          (x + 14, min(y + 8, 159.5)), (x - 7, min(y + 8, 159.5))], 3), SHOE)

def body_front_back(direction, pose):
    c, p = Canvas(), FRONT_POSES[pose]
    for leg in (p['legL'], p['legR']):            # 腿（內著長褲）
        c.limb(leg, 14.5, PANTS)
    for leg in (p['legL'], p['legR']):
        shoe_front(c, leg[-1])
    c.poly([(52, 55), (68, 55), (68, 79), (52, 79)], SKIN)          # 頸
    c.ellipse([52, 57, 68, 68], SKIN_SH, outline=None)               # 下巴陰影
    torso = smooth_closed([(41, 72), (79, 72), (81, 92), (78, 110),
                           (42, 110), (39, 92)], 5)
    c.poly(torso, INNER)                                             # 內著軀幹
    c.poly([(70, 73), (79, 74), (80, 92), (77, 109), (70, 109)], INNER_SH, outline=None)
    if direction == 'front':
        c.arc([49, 66, 71, 84], 0, 180, OUT, 1.8)                    # 領口
        c.ellipse([51, 68, 69, 79], SKIN, outline=None)
        c.arc([49, 66, 71, 84], 0, 180, OUT, 1.8)
    else:
        c.line([(60, 76), (60, 108)], INNER_SH, 2.0)                 # 背中線
    for arm in (p['armL'], p['armR']):                               # 手臂（膚）
        c.limb(arm, 12, SKIN)
        hx, hy = arm[-1]
        c.ellipse([hx - 6, hy - 6, hx + 6, hy + 7], SKIN)           # 手
    for ex in (29, 91):                                              # 耳
        c.ellipse([ex - 4.5, 37, ex + 4.5, 50], SKIN)
    c.poly(head_front_pts(), SKIN)                                   # 頭（頂 y≈1, 下巴 y64）
    c.arc([38, 8, 86, 58], 300, 60, SKIN_SH, 3.2)                    # 右側臉陰影弧（頭形內）
    if direction == 'front':
        draw_face(c, pose)
    else:
        c.arc([36, 38, 84, 66], 15, 165, (170, 162, 152, 255), 1.8)  # 後腦髮際線提示
    return c

def body_side(pose):
    c, p = Canvas(), SIDE_POSES[pose]
    c.limb(p['legF'], 13.5, INNER_SH); shoe_side(c, p['legF'][-1])   # 遠側腿
    c.limb(p['armF'], 11, SKIN_SH)                                   # 遠側臂
    hx, hy = p['armF'][-1]; c.ellipse([hx - 5.5, hy - 5.5, hx + 5.5, hy + 6.5], SKIN_SH)
    c.limb(p['legN'], 14.5, PANTS); shoe_side(c, p['legN'][-1])      # 近側腿
    c.poly([(49, 54), (66, 56), (66, 80), (48, 80)], SKIN)           # 頸
    torso = smooth_closed([(47, 72), (70, 72), (75, 90), (72, 110),
                           (46, 110), (44, 90)], 5)
    c.poly(torso, INNER)
    c.poly([(64, 73), (71, 74), (74, 90), (71, 109), (64, 109)], INNER_SH, outline=None)
    c.limb(p['armN'], 12, SKIN)                                      # 近側臂
    hx, hy = p['armN'][-1]; c.ellipse([hx - 6, hy - 6, hx + 6, hy + 7], SKIN)
    c.poly(smooth_closed(HEAD_SIDE_PTS, 5), SKIN)                    # 頭（下巴/頸 y64）
    c.ellipse([46, 38, 55, 50], SKIN)                                # 耳
    c.arc([48, 41, 53.5, 47.5], 270, 90, (160, 150, 140, 255), 1.4)
    c.ellipse([69, 36, 76.5, 46], (52, 40, 34, 255), outline=None)   # 眼
    c.ellipse([70.5, 37.5, 73.5, 41], (255, 255, 255, 255), outline=None)
    c.arc([66, 29, 79, 38], 195, 340, OUT, 2.2)                      # 眉
    if pose == 'talk':
        c.ellipse([77, 50, 84, 57], (120, 62, 54, 255))
    else:
        c.arc([74, 47, 85, 55], 10, 150, OUT, 1.8)                   # 嘴
    c.ellipse([68, 46, 78, 52], (238, 208, 200, 150), outline=None)  # 腮紅
    return c

# ---------------------------------------------------------------- hair
def hair_cap_front(c, fringe_y=30):
    pts = [(28, 44), (27, 26), (34, 10), (48, 2), (72, 2), (86, 10),
           (93, 26), (92, 44), (84, 34), (76, fringe_y), (68, 35),
           (60, fringe_y), (52, 35), (44, fringe_y), (36, 34)]
    c.poly(smooth_closed(pts, 4), GRAY)
    c.arc([36, 6, 72, 30], 180, 300, GRAY_HI, 3.0)

def hair(style, direction):
    c = Canvas()
    if direction == 'front':
        if style == 'short':
            hair_cap_front(c)
        elif style == 'long':
            for sx in (24, 96):                   # 兩側長髮垂至腰
                s = 1 if sx < 60 else -1
                c.poly(smooth_closed([(sx, 18), (sx + 14 * s, 12), (sx + 15 * s, 60),
                                      (sx + 12 * s, 106), (sx + 4 * s, 110),
                                      (sx - 2 * s, 70), (sx - 2 * s, 34)], 4), GRAY)
                c.line([(sx + 6 * s, 30), (sx + 7 * s, 96)], GRAY_SH, 2.4)
            hair_cap_front(c, 28)
        elif style == 'ponytail':
            c.poly(smooth_closed([(84, 14), (98, 20), (102, 52), (98, 94),
                                  (90, 98), (86, 60), (84, 30)], 4), GRAY)  # 馬尾
            c.line([(93, 30), (94, 86)], GRAY_SH, 2.4)
            hair_cap_front(c, 27)
            c.ellipse([82, 10, 94, 22], GRAY_DK)  # 綁帶
        elif style == 'bun':
            c.ellipse([71, 1, 97, 27], GRAY)      # 側後髮髻
            c.arc([76, 5, 92, 21], 180, 330, GRAY_SH, 2.2)
            hair_cap_front(c, 27)
        elif style == 'mohawk':
            c.poly([(50, 30), (52, 8), (56, 20), (60, 1), (64, 20),
                    (68, 8), (70, 30), (64, 34), (56, 34)], GRAY)
            c.arc([30, 14, 58, 44], 160, 260, GRAY_SH, 3.0)   # 剃短側邊
            c.arc([62, 14, 90, 44], 280, 20, GRAY_SH, 3.0)
        elif style == 'bald':
            c.arc([38, 4, 78, 34], 190, 300, GRAY_DK, 1.8)    # 幾根髮絲＋光澤
            c.arc([44, 2, 82, 30], 200, 295, GRAY_DK, 1.5)
            c.arc([34, 10, 62, 36], 185, 265, (228, 228, 228, 255), 2.6)
    elif direction == 'side':
        cap = [(34, 40), (34, 22), (44, 6), (64, 1), (80, 8), (87, 22),
               (80, 26), (68, 22), (54, 26), (44, 34), (40, 44)]
        if style == 'short':
            c.poly(smooth_closed(cap, 4), GRAY)
            c.arc([40, 5, 72, 26], 180, 300, GRAY_HI, 3.0)
        elif style == 'long':
            c.poly(smooth_closed([(30, 14), (48, 4), (58, 20), (52, 60),
                                  (50, 106), (38, 110), (30, 70), (28, 34)], 4), GRAY)
            c.line([(40, 26), (41, 96)], GRAY_SH, 2.4)
            c.poly(smooth_closed(cap, 4), GRAY)
        elif style == 'ponytail':
            c.poly(smooth_closed([(40, 12), (26, 20), (22, 54), (27, 96),
                                  (36, 98), (38, 58), (42, 28)], 4), GRAY)
            c.poly(smooth_closed(cap, 4), GRAY)
            c.ellipse([34, 8, 47, 20], GRAY_DK)
        elif style == 'bun':
            c.ellipse([24, 2, 50, 28], GRAY)
            c.arc([29, 6, 45, 22], 180, 330, GRAY_SH, 2.2)
            c.poly(smooth_closed(cap, 4), GRAY)
        elif style == 'mohawk':
            c.poly([(40, 26), (46, 6), (54, 18), (62, 1), (70, 16),
                    (80, 8), (84, 24), (70, 28), (52, 30)], GRAY)
            c.arc([36, 16, 62, 44], 170, 265, GRAY_SH, 3.0)
        elif style == 'bald':
            c.arc([40, 3, 80, 30], 190, 300, GRAY_DK, 1.8)
            c.arc([36, 8, 66, 34], 185, 268, (228, 228, 228, 255), 2.6)
    else:  # back
        if style == 'short':
            c.poly(smooth_closed([(28, 50), (27, 24), (38, 7), (60, 1), (82, 7),
                                  (93, 24), (92, 50), (78, 56), (60, 52), (42, 56)], 4), GRAY)
            c.arc([38, 6, 76, 34], 180, 305, GRAY_HI, 3.0)
        elif style == 'long':
            c.poly(smooth_closed([(27, 30), (34, 8), (60, 1), (86, 8), (93, 30),
                                  (90, 104), (78, 112), (60, 106), (42, 112),
                                  (30, 104)], 4), GRAY)
            for lx in (44, 60, 76):
                c.line([(lx, 24), (lx, 98)], GRAY_SH, 2.2)
        elif style == 'ponytail':
            c.poly(smooth_closed([(28, 46), (27, 22), (40, 6), (60, 1), (80, 6),
                                  (93, 22), (92, 46), (76, 52), (60, 48), (44, 52)], 4), GRAY)
            c.poly(smooth_closed([(52, 16), (68, 16), (70, 62), (64, 104),
                                  (56, 104), (50, 62)], 4), GRAY)
            c.line([(60, 30), (60, 94)], GRAY_SH, 2.4)
            c.ellipse([51, 10, 69, 24], GRAY_DK)
        elif style == 'bun':
            c.ellipse([46, 0.5, 74, 26], GRAY)
            c.arc([52, 4, 68, 20], 180, 330, GRAY_SH, 2.2)
            c.poly(smooth_closed([(28, 48), (27, 24), (40, 8), (60, 4), (80, 8),
                                  (93, 24), (92, 48), (76, 54), (60, 50), (44, 54)], 4), GRAY)
        elif style == 'mohawk':
            c.poly([(51, 58), (53, 14), (57, 26), (60, 2), (63, 26),
                    (67, 14), (69, 58), (63, 62), (57, 62)], GRAY)
            c.arc([30, 14, 56, 46], 160, 260, GRAY_SH, 3.0)
            c.arc([64, 14, 90, 46], 280, 20, GRAY_SH, 3.0)
        elif style == 'bald':
            c.arc([38, 4, 78, 34], 190, 300, GRAY_DK, 1.8)
            c.arc([34, 10, 62, 36], 185, 265, (228, 228, 228, 255), 2.6)
    return c

# ---------------------------------------------------------------- clothing
def sleeve(c, arm, style):
    if style == 'vest':
        return
    wdt = 21 if style == 'robe' else 16.5
    if style == 'tunic':                          # 短袖至肘
        c.limb([arm[0], arm[1]], 17.5, GRAY)
        ex, ey = arm[1]
        c.ellipse([ex - 8.5, ey - 8.5, ex + 8.5, ey + 8.5], GRAY_SH)
    else:                                         # 長袖至腕前（露手）
        wrist = (arm[1][0] + (arm[2][0] - arm[1][0]) * 0.82,
                 arm[1][1] + (arm[2][1] - arm[1][1]) * 0.82)
        c.limb([arm[0], arm[1], wrist], wdt, GRAY)
        c.line([arm[0], arm[1]], GRAY_SH, 2.0)

def clothing(style, direction, pose):
    c = Canvas()
    if direction in ('front', 'back'):
        p = FRONT_POSES[pose]
        hem = {'tunic': 117, 'jacket': 113, 'vest': 111, 'robe': 143}[style]
        flare = 9 if style == 'robe' else 2
        torso = smooth_closed([(40, 71), (80, 71), (82, 92),
                               (79 + flare, hem), (41 - flare, hem), (38, 92)], 5)
        if style in ('jacket', 'vest') and direction == 'front':
            for sgn in (-1, 1):                   # 敞開前襟兩片
                cx = 60 + sgn * 20
                panel = smooth_closed([(60 + sgn * 3, 73), (60 + sgn * 20, 71),
                                       (60 + sgn * 22, 92), (60 + sgn * 19, hem),
                                       (60 + sgn * 6, hem), (60 + sgn * 5, 92)], 4)
                c.poly(panel, GRAY)
                c.line([(60 + sgn * 6, 78), (60 + sgn * 7, hem - 4)], GRAY_DK, 2.2)
                c.poly([(cx - 6, hem - 16), (cx + 6, hem - 16),
                        (cx + 6, hem - 6), (cx - 6, hem - 6)], GRAY_SH)  # 口袋
            if style == 'jacket':                 # 領子
                c.poly([(44, 70), (60, 82), (52, 70)], GRAY_DK)
                c.poly([(76, 70), (60, 82), (68, 70)], GRAY_DK)
        else:
            c.poly(torso, GRAY)
            c.poly([(71, 72), (80, 73), (81, 92), (78 + flare, hem - 1),
                    (71, hem - 1)], GRAY_SH, outline=None)   # 右側陰影
            if direction == 'front' and style == 'tunic':
                c.poly([(50, 71), (70, 71), (60, 84)], GRAY_DK)      # V 領
            if direction == 'front' and style == 'robe':
                c.line([(46, 72), (72, 98)], GRAY_DK, 3.0)           # 交襟
                c.line([(74, 72), (58, 92)], GRAY_SH, 2.4)
            if direction == 'back':
                c.line([(60, 76), (60, hem - 6)], GRAY_SH, 2.2)
            if style == 'vest' and direction == 'back':
                c.line([(44, 84), (76, 84)], GRAY_DK, 2.4)
        belt_y = 104 if style != 'robe' else 102
        c.poly([(40 - (4 if style == 'robe' else 0), belt_y),
                (80 + (4 if style == 'robe' else 0), belt_y),
                (80 + (4 if style == 'robe' else 0), belt_y + 7),
                (40 - (4 if style == 'robe' else 0), belt_y + 7)], GRAY_DK)
        c.ellipse([55, belt_y + 0.5, 65, belt_y + 6.5], GRAY_HI)     # 帶扣
        c.line([(41 - flare, hem - 5), (79 + flare, hem - 5)], GRAY_SH, 2.6)  # 下襬飾
        sleeve(c, p['armL'], style); sleeve(c, p['armR'], style)
    else:  # side
        p = SIDE_POSES[pose]
        hem = {'tunic': 117, 'jacket': 113, 'vest': 111, 'robe': 143}[style]
        flare = 7 if style == 'robe' else 1
        torso = smooth_closed([(46, 71), (71, 71), (76, 90),
                               (73 + flare, hem), (44 - flare, hem), (43, 90)], 5)
        c.poly(torso, GRAY)
        c.poly([(64, 72), (71, 73), (75, 90), (72 + flare, hem - 1),
                (64, hem - 1)], GRAY_SH, outline=None)
        if style == 'jacket':
            c.line([(70, 74), (72, hem - 4)], GRAY_DK, 2.4)          # 前襟邊
            c.poly([(52, 70), (68, 70), (62, 80)], GRAY_DK)          # 領
        if style == 'robe':
            c.line([(68, 73), (52, 96)], GRAY_DK, 2.8)
        c.poly([(44 - (3 if style == 'robe' else 0), 103),
                (74 + (3 if style == 'robe' else 0), 103),
                (74 + (3 if style == 'robe' else 0), 110),
                (44 - (3 if style == 'robe' else 0), 110)], GRAY_DK)  # 腰帶
        c.line([(45 - flare, hem - 5), (72 + flare, hem - 5)], GRAY_SH, 2.6)
        if style != 'vest':
            sleeve(c, p['armF'], style)           # 遠側袖（先畫，較暗由 tint 前灰階近似）
        sleeve(c, p['armN'], style)
    return c

# ---------------------------------------------------------------- hat
def hat(style, direction):
    c = Canvas()
    if style == 'cap':
        if direction == 'front':
            c.poly(smooth_closed([(30, 27), (33, 10), (48, 2), (72, 2),
                                  (87, 10), (90, 27), (72, 31), (48, 31)], 4), GRAY)
            c.ellipse([24, 24, 96, 35], GRAY_SH)  # 帽簷
            c.line([(60, 3), (60, 28)], GRAY_SH, 2.0)
            c.ellipse([56, 1, 64, 7], GRAY_DK)
        elif direction == 'side':
            c.poly(smooth_closed([(36, 27), (40, 9), (58, 2), (78, 7),
                                  (86, 24), (70, 29), (48, 29)], 4), GRAY)
            c.ellipse([66, 23, 104, 33], GRAY_SH)  # 朝右帽簷
            c.ellipse([54, 1, 62, 7], GRAY_DK)
        else:
            c.poly(smooth_closed([(30, 28), (33, 10), (48, 2), (72, 2),
                                  (87, 10), (90, 28), (72, 32), (48, 32)], 4), GRAY)
            c.poly([(46, 26), (74, 26), (74, 33), (46, 33)], GRAY_DK)  # 調節帶
    elif style == 'hood':
        if direction == 'front':
            c.poly(smooth_closed([(24, 66), (23, 30), (36, 7), (60, 0.5),
                                  (84, 7), (97, 30), (96, 66), (88, 84),
                                  (32, 84)], 5), GRAY)
            c.erase_ellipse([33, 12, 87, 68])     # 臉部開口
            c.ellipse([33, 12, 87, 68], (0, 0, 0, 0), outline=OUT, width=2.4)
            c.line([(40, 78), (80, 78)], GRAY_SH, 2.4)
            c.line([(52, 80), (50, 92)], GRAY_DK, 2.6)   # 抽繩
            c.line([(68, 80), (70, 92)], GRAY_DK, 2.6)
        elif direction == 'side':
            c.poly(smooth_closed([(30, 70), (28, 28), (44, 5), (68, 1),
                                  (86, 14), (88, 40), (82, 66), (76, 84),
                                  (38, 84)], 5), GRAY)
            c.erase_ellipse([48, 12, 92, 66])
            c.arc([48, 12, 92, 66], 300, 130, OUT, 2.4)
            c.line([(44, 78), (74, 78)], GRAY_SH, 2.4)
        else:
            c.poly(smooth_closed([(24, 68), (23, 30), (36, 7), (60, 0.5),
                                  (84, 7), (97, 30), (96, 68), (86, 86),
                                  (34, 86)], 5), GRAY)
            c.arc([36, 12, 84, 60], 180, 360, GRAY_SH, 2.6)
            c.line([(60, 8), (60, 80)], GRAY_SH, 2.2)
    elif style == 'goggles':
        if direction == 'front':
            c.poly([(27, 17), (93, 17), (93, 28), (27, 28)], GRAY_DK)  # 頭帶
            for gx in (46, 74):
                c.ellipse([gx - 12, 12, gx + 12, 34], GRAY_DK)
                c.ellipse([gx - 8.5, 15.5, gx + 8.5, 30.5], (205, 220, 224, 255))
                c.line([(gx - 5, 27), (gx + 3, 18)], GRAY_HI, 2.6)
            c.poly([(56, 19), (64, 19), (64, 26), (56, 26)], GRAY_DK)
        elif direction == 'side':
            c.poly([(33, 16), (88, 16), (88, 27), (33, 27)], GRAY_DK)
            c.ellipse([58, 11, 84, 34], GRAY_DK)
            c.ellipse([62, 14.5, 80, 30.5], (205, 220, 224, 255))
            c.line([(66, 27), (74, 17)], GRAY_HI, 2.6)
        else:
            c.poly([(27, 16), (93, 16), (93, 28), (27, 28)], GRAY_DK)
            c.ellipse([52, 18, 68, 27], GRAY)     # 帶扣
    return c

# ---------------------------------------------------------------- held
def held(style, direction, pose):
    c = Canvas()
    hand = (FRONT_POSES[pose]['armR'][-1] if direction == 'front'
            else SIDE_POSES[pose]['armN'][-1])
    hx, hy = hand
    if style == 'club':
        tip = (min(hx + 20, 100), hy - 54)   # 避免 walk/talk 手位靠邊時裁切
        for i in range(13):                       # 漸粗木棍
            t = i / 12
            x, y = hx + (tip[0] - hx) * t, hy + (tip[1] - hy) * t
            r = 4.5 + 6.5 * t
            c.ellipse([x - r - 1.8, y - r - 1.8, x + r + 1.8, y + r + 1.8], OUT, outline=None)
        for i in range(13):
            t = i / 12
            x, y = hx + (tip[0] - hx) * t, hy + (tip[1] - hy) * t
            r = 4.5 + 6.5 * t
            c.ellipse([x - r, y - r, x + r, y + r], (166, 118, 74, 255), outline=None)
        c.line([(hx + 6, hy - 16), (hx + 20, hy - 44)], (128, 86, 50, 255), 2.2)
        c.ellipse([hx - 6, hy - 6, hx + 6, hy + 7], (0, 0, 0, 0), outline=None)
    elif style == 'bow':
        # 弓身向右彎、握把在手邊、弦在左；箭向右
        cx, cy, rx, ry = hx - 2, hy - 6, 19, 52   # 弓身外移，握把貼手
        c.arc([cx - rx, cy - ry, cx + rx, cy + ry], 300, 60, OUT, 5.6)
        c.arc([cx - rx, cy - ry, cx + rx, cy + ry], 300, 60, (128, 86, 50, 255), 3.6)
        ends = [(cx + rx * math.cos(math.radians(a)),
                 cy + ry * math.sin(math.radians(a))) for a in (300, 60)]
        c.line(ends, (90, 74, 60, 255), 1.6)                               # 弦
        ax = min(hx + 20, 106)
        c.line([(ends[0][0], hy), (ax, hy)], (150, 110, 66, 255), 2.6)  # 箭
        c.poly([(ax, hy - 4), (ax + 7, hy), (ax, hy + 4)], (170, 175, 180, 255))
    elif style == 'wrench':
        tip = (min(hx + 18, 100), hy - 42)
        c.limb([(hx, hy), tip], 8, (168, 174, 180, 255))
        c.ellipse([tip[0] - 11, tip[1] - 11, tip[0] + 11, tip[1] + 11],
                  (186, 192, 198, 255))
        c.erase_poly([(tip[0] + 2, tip[1] - 12), (tip[0] + 13, tip[1] - 4),
                      (tip[0] + 4, tip[1] + 2), (tip[0] - 1, tip[1] - 5)])
        c.ellipse([tip[0] - 4, tip[1] - 4, tip[0] + 4, tip[1] + 4],
                  (140, 146, 152, 255), outline=None)
    return c

# ---------------------------------------------------------------- generate
def build_sprites():
    sprites = {}                                  # key -> PIL Image 120x160
    def add(key, canvas):
        sprites[key] = canvas.finish(key)
    for direction in DIRS:
        for pose in (BACK_POSES if direction == 'back' else POSES):
            add(f'body_base_{direction}_{pose}',
                body_side(pose) if direction == 'side'
                else body_front_back(direction, pose))
    for style in HAIR_STYLES:
        for direction in DIRS:
            add(f'hair_{style}_{direction}_idle', hair(style, direction))
    for style in CLOTH_STYLES:
        for direction in DIRS:
            for pose in (BACK_POSES if direction == 'back' else POSES):
                add(f'clothing_{style}_{direction}_{pose}',
                    clothing(style, direction, pose))
    for style in HAT_STYLES:
        for direction in DIRS:
            if style == 'none':
                im = Image.new('RGBA', (W, H), (0, 0, 0, 0))
                im.putpixel((0, 0), (0, 0, 0, 1))  # 佔位：key 完整、不可見
                sprites[f'hat_none_{direction}_idle'] = im
            else:
                add(f'hat_{style}_{direction}_idle', hat(style, direction))
    for style in HELD_STYLES:
        for direction in ('front', 'side'):
            for pose in POSES:
                if style == 'none':
                    im = Image.new('RGBA', (W, H), (0, 0, 0, 0))
                    im.putpixel((0, 0), (0, 0, 0, 1))
                    sprites[f'held_none_{direction}_{pose}'] = im
                else:
                    add(f'held_{style}_{direction}_{pose}',
                        held(style, direction, pose))
    return sprites

def tint(im, rgb):
    r, g, b, a = im.split()
    scale = lambda ch, v: ch.point(lambda p: p * v // 255)
    return Image.merge('RGBA', (scale(r, rgb[0]), scale(g, rgb[1]),
                                scale(b, rgb[2]), a))

def compose(sprites, direction, pose, skin, hair_style, hair_rgb,
            cloth_style, cloth_rgb, hat_style, hat_rgb, held_style):
    im = tint(sprites[f'body_base_{direction}_{pose}'], skin)
    im.alpha_composite(tint(sprites[f'clothing_{cloth_style}_{direction}_{pose}'], cloth_rgb))
    im.alpha_composite(tint(sprites[f'hair_{hair_style}_{direction}_idle'], hair_rgb))
    im.alpha_composite(tint(sprites[f'hat_{hat_style}_{direction}_idle'], hat_rgb))
    if direction in ('front', 'side'):
        im.alpha_composite(sprites[f'held_{held_style}_{direction}_{pose}'])
    return im

def font(size):
    for path in ('/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc',
                 '/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc',
                 '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'):
        if pathlib.Path(path).exists():
            try: return ImageFont.truetype(path, size)
            except Exception: pass
    return ImageFont.load_default()

def make_sheet(sprites):
    combos = [  # skin, hair, hair_rgb, cloth, cloth_rgb, hat, hat_rgb, held, label
        ((246, 205, 170), 'short',    (52, 44, 40),    'tunic',  (96, 138, 92),   'none',    (255, 255, 255), 'club',   'short/tunic/club'),
        ((198, 140, 96),  'long',     (150, 62, 34),   'robe',   (88, 76, 140),   'none',    (255, 255, 255), 'bow',    'long/robe/bow'),
        ((120, 76, 50),   'mohawk',   (196, 60, 52),   'vest',   (196, 140, 60),  'goggles', (150, 96, 52),   'wrench', 'mohawk/vest/wrench'),
        ((246, 214, 186), 'ponytail', (232, 168, 72),  'jacket', (70, 96, 150),   'cap',     (180, 64, 56),   'none',   'ponytail/jacket/cap'),
        ((226, 176, 132), 'bun',      (40, 36, 34),    'robe',   (176, 84, 84),   'none',    (255, 255, 255), 'bow',    'bun/robe/bow'),
        ((168, 112, 76),  'bald',     (120, 120, 120), 'tunic',  (200, 180, 150), 'hood',    (92, 110, 88),   'club',   'bald/tunic/hood'),
        ((250, 222, 198), 'long',     (226, 226, 232), 'jacket', (52, 58, 66),    'goggles', (96, 72, 48),    'wrench', 'long/jacket/goggles'),
        ((140, 92, 62),   'short',    (70, 110, 170),  'vest',   (120, 84, 52),   'cap',     (72, 128, 96),   'bow',    'short/vest/cap'),
    ]
    cell_w, label_h = 148, 22
    rows = []
    rows.append(('combos: skin x hair x clothing x hat x held (front idle, tinted)',
                 [compose(sprites, 'front', 'idle', *c[:8]) for c in combos],
                 [c[8] for c in combos]))
    d0 = combos[1]
    dirs = [compose(sprites, 'front', 'idle', *d0[:8]),
            compose(sprites, 'side', 'idle', *d0[:8]),
            compose(sprites, 'back', 'idle', *d0[:8]),
            compose(sprites, 'side', 'idle', *d0[:8]).transpose(Image.FLIP_LEFT_RIGHT)]
    rows.append(('four directions (side faces right; 4th = mirrored side)',
                 dirs, ['front', 'side', 'back', 'side (mirrored)']))
    rows.append(('front poses (idle/walk1/walk2/work/carry/talk)',
                 [compose(sprites, 'front', p, *combos[0][:8]) for p in POSES], POSES))
    rows.append(('side poses',
                 [compose(sprites, 'side', p, *combos[2][:8]) for p in POSES], POSES))

    title_h, row_h = 46, H + label_h + 30
    sheet_w = cell_w * 8 + 16
    sheet_h = title_h + row_h * len(rows) + row_h + 16
    sheet = Image.new('RGBA', (sheet_w, sheet_h), (243, 238, 226, 255))
    d = ImageDraw.Draw(sheet)
    d.text((12, 10), 'Nuwa appearance layers - 2.5 head ratio '
           '(canvas 120x160, chin y64, shoulder y72, hip y108, feet y160)',
           fill=(74, 52, 38), font=font(19))
    y = title_h
    for title, ims, labels in rows:
        d.text((12, y), title, fill=(110, 84, 62), font=font(15))
        top = y + 24
        d.line([(8, top + 64), (sheet_w - 8, top + 64)], fill=(196, 84, 72), width=1)
        d.text((sheet_w - 92, top + 52), 'chin y64', fill=(196, 84, 72), font=font(12))
        d.line([(8, top + H), (sheet_w - 8, top + H)], fill=(150, 134, 112), width=1)
        for i, (im, lab) in enumerate(zip(ims, labels)):
            x = 8 + i * cell_w + (cell_w - W) // 2
            sheet.alpha_composite(im, (x, top))
            d.text((8 + i * cell_w + 6, top + H + 4), lab,
                   fill=(74, 52, 38), font=font(13))
        y += row_h
    # 8 角色 idle 頭身比對照（原圖底對齊，紅線 = 規格下巴 y64）
    d.text((12, y), 'existing char0-7 idle vs chin y64 spec line '
           '(measured chin: 64/63/79/76/85 robot/75/83/54)',
           fill=(110, 84, 62), font=font(15))
    top = y + 24
    d.line([(8, top + 64), (sheet_w - 8, top + 64)], fill=(196, 84, 72), width=2)
    d.line([(8, top + H), (sheet_w - 8, top + H)], fill=(150, 134, 112), width=1)
    measured = [64, 63, 79, 76, 85, 75, 83, 54]
    for i in range(8):
        p = ROOT / f'client/assets/char{i}_idle.png'
        if not p.exists():
            continue
        im = Image.open(p).convert('RGBA')
        x = 8 + i * cell_w + (cell_w - im.width) // 2
        sheet.alpha_composite(im, (x, top + H - im.height))
        d.line([(8 + i * cell_w + 10, top + measured[i]),
                (8 + (i + 1) * cell_w - 10, top + measured[i])],
               fill=(70, 110, 180), width=2)
        d.text((8 + i * cell_w + 6, top + H + 4),
               f'char{i} chin~{measured[i]}', fill=(74, 52, 38), font=font(13))
    SHEET_OUT.parent.mkdir(parents=True, exist_ok=True)
    sheet.convert('RGB').save(SHEET_OUT)
    return SHEET_OUT

def main():
    sprites = build_sprites()
    for out_dir in OUT_DIRS:
        out_dir.mkdir(parents=True, exist_ok=True)
    js = {}
    for key in sorted(sprites):
        im = sprites[key]
        for out_dir in OUT_DIRS:
            im.save(out_dir / f'app_{key}.png', optimize=True)
        buf = io.BytesIO(); im.save(buf, 'PNG', optimize=True)
        js[key] = 'data:image/png;base64,' + base64.b64encode(buf.getvalue()).decode()
    JS_OUT.parent.mkdir(parents=True, exist_ok=True)
    JS_OUT.write_text(
        '// Nuwa appearance layers (T-ART-10, tools/gen_appearance.py).\n'
        '// key = {layer}_{style}_{dir}_{pose}; body/hair/clothing/hat are\n'
        '// grayscale-ish for multiply tint; hair/hat only *_idle (shared by\n'
        '// all poses); back carry/talk fall back to back idle/walk.\n'
        'const APPEARANCE_SPRITES=' + json.dumps(js) + ';\n', encoding='utf-8')
    sheet = make_sheet(sprites)
    by_layer = {}
    for k in sprites:
        by_layer[k.split('_')[0]] = by_layer.get(k.split('_')[0], 0) + 1
    print(f'generated {len(sprites)} sprites {by_layer}')
    print(f'png -> {OUT_DIRS[0]} , {OUT_DIRS[1]}')
    print(f'js  -> {JS_OUT} ({JS_OUT.stat().st_size} bytes)')
    print(f'sheet -> {sheet}')

if __name__ == '__main__':
    main()
