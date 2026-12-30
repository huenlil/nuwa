class_name NuwaI18n
## Centralized display-name lookup tables for Nuwa Godot client.
## Mirrors docs/ui-spec.md and mods/tech/tech.json.
## Unknown keys fall back to the raw key (never blank).

const TERRAIN_ZH := {
	0: "草地",
	1: "泥土",
	2: "地板",
	3: "道路",
	4: "沙地",
	5: "淺水",
	6: "深水",
}

const OBJECTS_ZH := {
	1: "樹",
	2: "牆",
	3: "床",
	4: "通用工作台",
	5: "儲物區",
	6: "終端機",
	7: "種植區",
	8: "門",
	9: "桌子",
	10: "椅子",
	11: "燈",
	12: "暖爐",
	13: "水缸",
	14: "研究台",
	15: "爐灶",
	16: "加工台",
	17: "漿果叢",
	18: "水井",
	19: "睡袋",
	20: "太陽能板",
	21: "風力發電機",
	22: "燃木發電機",
	23: "電池",
	24: "中繼站",
	25: "灑水器",
	26: "營火",
	27: "棋桌",
}

const ZONES_ZH := {
	5: "儲物區",
	7: "種植區",
}

const ITEMS_ZH := {
	"food": "食物",
	"preserved_food": "保存食物",
	"clean_water": "淨水",
	"raw_water": "生水",
	"dirty_water": "生水",
	"wood": "木材",
	"plank": "木板",
	"stone": "石材",
	"stone_brick": "石磚",
	"iron": "鐵礦",
	"steel": "鋼材",
	"gold": "金礦",
	"coal": "煤礦",
	"scrap": "廢金屬",
	"wreck": "殘骸",
	"parts": "零件",
	"saw": "鋸子",
	"pot": "鍋具",
	"wrench": "扳手",
	"potato": "馬鈴薯",
	"rice": "稻米",
	"herb": "藥草",
	"beer": "啤酒",
	"medicine": "藥品",
	"advanced_medicine": "進階藥品",
	"standard_battery": "標準電池",
	"egg": "蛋",
	"milk": "牛奶",
	"wool": "羊毛",
	"stone_block": "石磚",
	"iron_ore": "鐵礦石",
	"gold_ore": "金礦石",
	"scrap_metal": "廢金屬",
	"meal": "餐點",
	"cheese": "起司",
	"meat": "肉",
	"leather": "皮革",
	"cloth": "布料",
	"clothing": "衣物",
	"leather_clothing": "皮衣",
	"prosthetic_arm": "義肢（手臂）",
	"prosthetic_leg": "義肢（腿）",
	"neural_implant": "神經植入體",
	"scrap_rifle": "廢料步槍",
	"rifle": "步槍",
	"pistol": "手槍",
	"revolver": "左輪手槍",
	"shotgun": "霰彈槍",
	"smg": "衝鋒槍",
	"machine_gun": "機槍",
	"bow": "弓",
	"arrow": "箭矢",
	"wire": "電線",
	"crossbow": "弩",
	"spear": "長矛",
	"club": "棍棒",
	"knife": "匕首",
	"sword": "劍",
	"axe": "斧",
	"machete": "砍刀",
	"laser_rifle": "雷射步槍",
	"charge_rifle": "電荷步槍",
	"sleeping_bag": "睡袋（已打包）",
}

const ACTIONS_ZH := {
	"core:chop": "砍樹",
	"core:gather": "採集",
	"core:mine": "開採",
	"core:eat": "進食",
	"core:sleep": "睡覺",
	"core:socialize": "社交",
	"core:relax": "放鬆",
	"core:clean": "清洗",
	"core:drink": "喝水",
	"core:fetch_water": "取水",
	"core:research": "研究",
	"core:haul": "搬運",
	"core:deliver": "運料",
	"core:build": "建造",
	"core:build_blueprint": "建造",
	"core:build_wall": "砌牆",
	"core:demolish": "拆除",
	"core:goto": "移動",
	"core:sow": "播種",
	"core:harvest": "收穫",
	"core:saw": "鋸木板",
	"core:bill": "生產",
	"core:drink_water": "喝水",
	"core:move_object": "搬移物件",
	"core:pack_sleeping_bag": "打包睡袋",
	"core:wash": "清洗",
	"example.survival_workshop:purify_water": "淨水",
	"example.survival_workshop:preserve_food": "保存食物",
	"example.survival_workshop:repair_machine": "維修機器",
	"example.survival_workshop:make_saw": "製作鋸子",
	"example.survival_workshop:make_pot": "製作鍋具",
	"example.survival_workshop:cut_stone": "切石磚",
	"example.survival_workshop:smelt_steel": "冶煉鋼材",
	"core:treat": "治療",
	"core:tame": "馴養",
	"core:extinguish": "滅火",
	"core:repair_object": "維修保養",
	"core:hunt": "獵殺",
	"hunt": "獵殺",
	"core:slaughter": "屠宰",
	"slaughter": "屠宰",
	"core:rescue": "救援",
	"rescue": "救援",
	"core:irrigate": "灌溉",
	"irrigate": "灌溉",
	"core:attack": "攻擊",
	"attack": "攻擊",
	"core:charge": "充電",
	"charge": "充電",
	"core:equip": "裝備武器",
	"equip": "裝備武器",
}

const ACTION_ICONS := {
	"core:sleep": "睡",
	"core:eat": "食",
	"core:charge": "電",
	"core:socialize": "聊",
	"core:relax": "憩",
	"core:research": "研",
	"core:chop": "伐",
	"core:gather": "採",
	"core:mine": "礦",
	"core:haul": "搬",
	"core:deliver": "運",
	"core:build": "建",
	"core:build_blueprint": "建",
	"core:build_wall": "牆",
	"core:demolish": "拆",
	"core:goto": "行",
	"core:sow": "播",
	"core:harvest": "收",
	"core:clean": "潔",
	"core:drink": "飲",
	"core:drink_water": "飲",
	"core:fetch_water": "水",
	"core:bill": "工",
	"core:move_object": "移",
	"core:wash": "洗",
	"example.survival_workshop:purify_water": "淨",
	"example.survival_workshop:preserve_food": "漬",
	"example.survival_workshop:repair_machine": "修",
	"core:hunt": "獵",
	"hunt": "獵",
	"core:slaughter": "屠",
	"slaughter": "屠",
	"core:rescue": "救",
	"rescue": "救",
	"core:irrigate": "灌",
	"irrigate": "灌",
	"core:attack": "戰",
	"attack": "戰",
	"core:equip": "裝",
	"equip": "裝",
}

const SKILL_ORDER := [
	"gathering", "farming", "construction", "crafting",
	"cooking", "medical", "research", "engineering",
	"shooting", "melee", "social", "art",
]

const SKILLS_ZH := {
	"gathering": "採集",
	"farming": "農耕",
	"construction": "建造",
	"crafting": "製作",
	"cooking": "烹飪",
	"medical": "醫療",
	"research": "研究",
	"engineering": "工程",
	"shooting": "射擊",
	"melee": "近戰",
	"social": "社交",
	"art": "藝術",
}

const TRAITS_ZH := {
	"afraid_of_dark": "怕黑",
	"bloodlust": "嗜血",
	"iron_stomach": "鐵胃",
	"nervous": "緊張",
	"night_owl": "夜貓子",
	"optimist": "樂觀",
	"pacifist": "和平主義",
	"robot_friendly": "親近機器人",
	"robot_wary": "提防機器人",
	"workaholic": "工作狂",
	"brave": "勇敢",
	"diligent": "勤勉",
	"cautious": "謹慎",
	"curious": "好奇",
	"solitary": "孤僻",
	"kind": "善良",
}

const SPECIES_ZH := {
	"Human": "人類",
	"Android": "仿生人",
	"Robot": "機器人",
	"Uploaded": "意識上傳者",
	"AI": "人工智慧",
}

const WORK_GROUPS_ZH := {
	"construction": "建造",
	"hauling": "搬運",
	"gathering": "採集",
	"production": "生產",
	"research": "研究",
	"social": "社交",
	"medical": "醫療",
	"animals": "動物",
	"farming": "農耕",
	"cooking": "烹飪",
	"crafting": "製作",
	"engineering": "工程",
	"cleaning": "清潔",
	"hunting": "狩獵",
	"mining": "採礦",
	"childcare": "育兒",
	"art": "藝術",
}

const SEASONS_ZH := {
	"spring": "春",
	"summer": "夏",
	"autumn": "秋",
	"fall": "秋",
	"winter": "冬",
}

const PHASES_ZH := {
	"dawn": "黎明",
	"day": "白天",
	"dusk": "黃昏",
	"night": "夜晚",
}

const STRUCTURES_ZH := {
	"wall": "木牆",
	"wood_wall": "木牆",
	"stone_wall": "石牆",
	"metal_wall": "金屬牆",
	"floor": "木地板",
	"road": "道路",
	"door": "門",
	"terminal": "終端機",
	"workbench": "通用工作台",
	"research_bench": "研究台",
	"stove": "爐灶",
	"crafting_bench": "加工台",
	"bed": "床",
	"table": "桌子",
	"chair": "椅子",
	"lamp": "燈",
	"heater": "暖爐",
	"water_tank": "水缸",
	"well": "水井",
	"stockpile": "儲物區",
	"growing": "種植區",
	"cabin2": "小木屋（2人）",
	"purify_water": "淨水",
	"preserve_food": "保存食物",
	"repair_machine": "維修機器",
	"make_saw": "製作鋸子",
	"make_pot": "製作鍋具",
	"cut_stone": "切石磚",
	"smelt_steel": "冶煉鋼材",
	"solar_panel": "太陽能板",
	"wind_turbine": "風力發電機",
	"wood_generator": "燃木發電機",
	"battery": "電池",
	"relay": "中繼站",
	"sleeping_bag": "睡袋",
	"make_medicine": "製作藥品",
	"medicine": "藥品",
	"make_advanced_medicine": "製作進階藥品",
	"advanced_medicine": "進階藥品",
	"herb_crop": "草藥作物",
	"rice_crop": "稻米作物",
	"workshop": "工作間",
	"sprinkler": "灑水器",
	"campfire": "營火",
	"chess_table": "棋桌",
	"wire": "電線",
	"arrow": "箭矢",
	"cook_potato_meal": "烹煮馬鈴薯餐",
	"cook_rice_meal": "烹煮米飯餐",
	"make_prosthetic_arm": "製作義肢（手臂）",
	"make_prosthetic_leg": "製作義肢（腿）",
	"make_neural_implant": "製作神經植入體",
	"make_club": "製作棍棒",
	"make_bow": "製作弓",
	"make_arrows": "製作箭矢",
}

const CATEGORIES_ZH := {
	"structure": "結構",
	"structures": "結構",
	"furniture": "家具",
	"recreation": "娛樂",
	"production": "生產",
	"power": "電力",
	"zone": "區域",
	"zones": "區域",
	"orders": "指定",
	"designation": "指定",
	"misc": "其他",
}

const MATERIALS_ZH := {
	"wood": "木材",
	"stone": "石材",
	"metal": "金屬",
	"steel": "鋼材",
}

const TECHS := [
	{"id": "comms_terminal", "name": "通訊終端", "cost": 60, "unlocks": "terminal"},
	{"id": "solar_power", "name": "太陽能發電", "cost": 80, "unlocks": "solar_panel"},
	{"id": "relay_network", "name": "中繼網路", "cost": 200, "unlocks": "relay"},
	{"id": "advanced_medicine", "name": "進階醫療", "cost": 350, "unlocks": "medicine"},
]

const TECHS_ZH := {
	"basic_electricity": "基礎電力",
	"batteries": "電池",
	"basic_medicine": "基礎醫療",
	"basic_agriculture": "基礎農業",
	"comms_terminal": "通訊終端",
	"solar_power": "太陽能發電",
	"relay_network": "中繼網路",
	"advanced_medicine": "進階醫療",
}

const MENU_DEFS := [
	{"id": "orders", "label": "指令", "impl": true},
	{"id": "architect", "label": "建築", "impl": true},
	{"id": "prefab", "label": "藍圖", "impl": true},
	{"id": "work", "label": "工作", "impl": true},
	{"id": "production", "label": "生產", "impl": true},
	{"id": "schedule", "label": "作息", "impl": true},
	{"id": "assign", "label": "指派", "impl": false},
	{"id": "animals", "label": "動物", "impl": true},
	{"id": "wildlife", "label": "野生", "impl": true},
	{"id": "research", "label": "研究", "impl": true},
	{"id": "world", "label": "貿易", "impl": true},
	{"id": "history", "label": "歷史", "impl": false},
	{"id": "factions", "label": "派系", "impl": true},
	{"id": "expedition", "label": "遠征", "impl": true},
	{"id": "ai", "label": "AI", "impl": true},
	{"id": "debug", "label": "除錯", "impl": true},
	{"id": "menu", "label": "選單", "impl": true},
]

const RECIPES_ZH := {
	"make_plank": "鋸木板",
	"purify_water": "淨水",
	"preserve_food": "保存食物",
	"repair_machine": "維修機器",
	"make_saw": "製作鋸子",
	"make_pot": "製作鍋具",
	"cut_stone_block": "切石磚",
	"smelt_steel": "冶煉鋼材",
	"make_medicine": "製作藥品",
	"make_advanced_medicine": "製作進階藥品",
	"make_standard_battery": "製作標準電池",
	"cook_meal": "烹煮餐點",
	"cook_potato_meal": "烹煮馬鈴薯餐",
	"cook_rice_meal": "烹煮米飯餐",
	"make_cheese": "製作起司",
	"weave_cloth": "織布",
	"tailor_clothing": "縫製衣物",
	"make_leather_clothing": "縫製皮衣",
	"make_prosthetic_arm": "製作義肢（手臂）",
	"make_prosthetic_leg": "製作義肢（腿）",
	"make_neural_implant": "製作神經植入體",
	"make_club": "製作棍棒",
	"make_bow": "製作弓",
	"make_arrows": "製作箭矢",
}

const INCIDENTS_ZH := {
	"fire": "火災",
	"tank_leak": "儲水倉破損漏水",
	"refugee": "難民求援",
	"refugees": "難民求援",
	"caravan_ambush": "商隊遇襲",
	"equipment_failure": "設備故障",
	"raid": "敵對襲擊",
	"hostile_raid": "敵對襲擊",
	"hostiles": "敵對者來襲",
}

# Weapons (combat/equip contract): pawn.weapon / gear.weapon ids.
const WEAPONS_ZH := {
	"scrap_rifle": "廢料步槍",
	"rifle": "步槍",
	"pistol": "手槍",
	"revolver": "左輪手槍",
	"shotgun": "霰彈槍",
	"smg": "衝鋒槍",
	"machine_gun": "機槍",
	"bow": "弓",
	"arrow": "箭矢",
	"wire": "電線",
	"crossbow": "弩",
	"spear": "長矛",
	"club": "棍棒",
	"knife": "匕首",
	"sword": "劍",
	"axe": "斧",
	"machete": "砍刀",
	"laser_rifle": "雷射步槍",
	"charge_rifle": "電荷步槍",
	"sleeping_bag": "睡袋（已打包）",
}

# Hostiles (snapshot.hostiles kind/type ids).
const HOSTILES_ZH := {
	"raider": "襲擊者",
	"bandit": "盜匪",
	"hostile_raider": "襲擊者",
	"hostile": "敵對者",
	"wild_dog": "野犬",
	"wolf": "狼",
	"mech": "機械體",
	"mechanoid": "機械體",
	"feral": "野性化者",
}

# Character backgrounds (refugee preview / pawn.background ids; free
# text from core falls back to itself).
const BACKGROUNDS_ZH := {
	"farmer": "農夫",
	"engineer": "工程師",
	"doctor": "醫生",
	"medic": "醫護人員",
	"soldier": "士兵",
	"teacher": "教師",
	"scavenger": "拾荒者",
	"hunter": "獵人",
	"cook": "廚師",
	"researcher": "研究員",
	"builder": "建築工",
	"mechanic": "技工",
	"artist": "藝術家",
	"child": "孩子",
	"elder": "長者",
	"trader": "商人",
	"nomad": "遊牧者",
	"refugee": "難民",
}

# Biomes (expedition destination / map_preview.biome ids).
const BIOMES_ZH := {
	"forest": "森林",
	"plains": "平原",
	"plain": "平原",
	"grassland": "草原",
	"mountain": "山地",
	"mountains": "山地",
	"wetland": "濕地",
	"swamp": "沼澤",
	"desert": "沙漠",
	"tundra": "凍原",
	"coast": "海岸",
	"ruins": "廢墟",
	"urban_ruins": "城市廢墟",
}

const SOURCE_ZH := {
	"l2_need": "L2需求",
	"l2_direction": "L2方向",
	"l2_default": "L2預設",
	"l3": "L3 AI",
	"player": "玩家",
	"default": "預設",
}

static func terrain_name(code: int) -> String:
	return str(TERRAIN_ZH.get(code, str(code)))

static func object_name(code: int) -> String:
	return str(OBJECTS_ZH.get(code, str(code)))

static func zone_name(code: int) -> String:
	return str(ZONES_ZH.get(code, str(code)))

static func item_name(id: String) -> String:
	return str(ITEMS_ZH.get(id, id))

static func action_name(id: String) -> String:
	if id == "" or id == "<null>":
		return "待機"
	return str(ACTIONS_ZH.get(id, id))

static func action_icon(id: String) -> String:
	if id == "" or id == "<null>":
		return "閒"
	return str(ACTION_ICONS.get(id, "工"))

static func skill_name(id: String) -> String:
	return str(SKILLS_ZH.get(id, id))

static func trait_name(id: String) -> String:
	return str(TRAITS_ZH.get(id, id))

static func species_name(id: String) -> String:
	return str(SPECIES_ZH.get(id, id))

static func work_group_name(id: String) -> String:
	return str(WORK_GROUPS_ZH.get(id, id))

static func season_name(id: String) -> String:
	return str(SEASONS_ZH.get(id, id))

static func phase_name(id: String) -> String:
	return str(PHASES_ZH.get(id, id))

static func structure_name(id: String) -> String:
	return str(STRUCTURES_ZH.get(id, id))

static func category_name(id: String) -> String:
	return str(CATEGORIES_ZH.get(id, id))

static func material_name(id: String) -> String:
	return str(MATERIALS_ZH.get(id, id))

static func tech_name(id: String) -> String:
	return str(TECHS_ZH.get(id, id))

static func recipe_name(id: String) -> String:
	return str(RECIPES_ZH.get(id, STRUCTURES_ZH.get(id, id)))

static func map_name(id: String) -> String:
	const MAPS_ZH := {
		"home": "主基地",
		"main": "主基地",
		"camp": "營地",
		"ruins": "廢墟",
		"forest": "森林",
		"mountain": "山區",
	}
	return str(MAPS_ZH.get(id, id))

static func reason_name(id: String) -> String:
	const REASONS_ZH := {
		"water_shortage": "缺水",
		"food_shortage": "缺糧",
		"medical_care": "醫療照護",
		"low_power": "電力不足",
		"power_outage": "停電",
		"wood_shortage": "缺木材",
		"plank_shortage": "缺木板",
		"stone_shortage": "缺石材",
		"water_security": "飲水保障",
		"food_security": "糧食保障",
		"defense": "防禦",
		"research": "研究",
		"construction": "建造",
		"harvest": "採收",
		"fallback": "離線備援規則",
	}
	return str(REASONS_ZH.get(id, id))

static func ai_rationale_text(s: String) -> String:
	var low := s.to_lower()
	if low.contains("offline/fallback") or low.contains("mock direction") or low.contains("ai disabled") or low == "fallback":
		return "離線備援規則"
	if low.contains("10061") or low.contains("connection refused"):
		return "離線無法連線"
	return s

static func incident_name(id: String) -> String:
	return str(INCIDENTS_ZH.get(id, id))

static func source_name(id: String) -> String:
	return str(SOURCE_ZH.get(id, id))

static func weapon_name(id: String) -> String:
	return str(WEAPONS_ZH.get(id, ITEMS_ZH.get(id, id)))

static func hostile_name(id: String) -> String:
	return str(HOSTILES_ZH.get(id, id))

static func background_name(id: String) -> String:
	return str(BACKGROUNDS_ZH.get(id, id))

static func biome_name(id: String) -> String:
	return str(BIOMES_ZH.get(id, id))

const DEATH_CAUSE_ZH := {
	"starvation": "飢餓致死",
	"bleeding": "失血過多",
	"injury": "重傷致死",
	"burn": "嚴重燒傷",
	"illness": "重病不治",
	"medical": "傷病致死",
	"unknown": "死因不明",
}

const DEATH_CAUSE_SHORT_ZH := {
	"starvation": "餓死",
	"bleeding": "失血",
	"injury": "重傷",
	"burn": "燒傷",
	"illness": "重病",
	"medical": "傷病",
	"unknown": "已死亡",
}

const DEATH_DETAIL_ZH := {
	"raider": "襲擊者",
	"wolf": "野狼",
	"fire": "火災",
	"combat": "戰鬥",
	"accident": "意外",
	"head": "頭部",
	"torso": "軀幹",
	"arm": "手臂",
	"leg": "腿部",
}

static func death_cause_text(cause: String, detail: String = "") -> String:
	var base := str(DEATH_CAUSE_ZH.get(cause, "死因不明" if cause == "" else cause))
	if detail != "" and detail != "<null>":
		var dzh := str(DEATH_DETAIL_ZH.get(detail, detail))
		return "%s（%s）" % [base, dzh]
	return base

static func death_cause_short(cause: String) -> String:
	return str(DEATH_CAUSE_SHORT_ZH.get(cause, "已死亡" if cause == "" else cause))
