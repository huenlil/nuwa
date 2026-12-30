class_name NuwaI18n
## Centralized i18n loader and lookup API for Nuwa Godot client.
## All display strings live in res://locales/{zh-Hant,en}.json.
## Unknown keys fall back to en.json and then the raw key (never blank).

static var _locale: Dictionary = {}
static var _fallback: Dictionary = {}
static var _lang: String = "zh-Hant"

const SKILL_ORDER := [
	"gathering", "farming", "construction", "crafting",
	"cooking", "medical", "research", "engineering",
	"shooting", "melee", "social", "art",
]

const WEAPON_IDS := [
	"scrap_rifle", "rifle", "pistol", "revolver", "shotgun", "smg",
	"machine_gun", "bow", "arrow", "wire", "crossbow", "spear",
	"club", "knife", "sword", "axe", "machete", "laser_rifle",
	"charge_rifle", "sleeping_bag",
]

const TECHS := [
	{"id": "comms_terminal", "cost": 60, "unlocks": "terminal"},
	{"id": "solar_power", "cost": 80, "unlocks": "solar_panel"},
	{"id": "relay_network", "cost": 200, "unlocks": "relay"},
	{"id": "advanced_medicine", "cost": 350, "unlocks": "medicine"},
]

const MENU_DEFS := [
	{"id": "orders", "impl": true},
	{"id": "architect", "impl": true},
	{"id": "prefab", "impl": true},
	{"id": "work", "impl": true},
	{"id": "production", "impl": true},
	{"id": "schedule", "impl": true},
	{"id": "assign", "impl": false},
	{"id": "animals", "impl": true},
	{"id": "wildlife", "impl": true},
	{"id": "research", "impl": true},
	{"id": "world", "impl": true},
	{"id": "history", "impl": false},
	{"id": "factions", "impl": true},
	{"id": "expedition", "impl": true},
	{"id": "ai", "impl": true},
	{"id": "debug", "impl": true},
	{"id": "menu", "impl": true},
]

static func _load_json_dict(path: String) -> Dictionary:
	if not FileAccess.file_exists(path):
		return {}
	var f := FileAccess.open(path, FileAccess.READ)
	if not f:
		return {}
	var parsed = JSON.parse_string(f.get_as_text())
	return parsed if parsed is Dictionary else {}

static func _ensure_loaded() -> void:
	if _fallback.is_empty():
		_fallback = _load_json_dict("res://locales/en.json")
	if _locale.is_empty():
		_locale = _load_json_dict("res://locales/zh-Hant.json")

static func load_locale(lang_pref: String = "system") -> String:
	_fallback = _load_json_dict("res://locales/en.json")
	var raw_loc := OS.get_locale()
	if lang_pref == "zh-Hant":
		raw_loc = "zh_TW"
	elif lang_pref == "en":
		raw_loc = "en"
	if raw_loc.begins_with("zh_TW") or raw_loc.begins_with("zh_HK") \
			or raw_loc.begins_with("zh_MO") or raw_loc.begins_with("zh_Hant") \
			or raw_loc.begins_with("zh-Hant"):
		_lang = "zh-Hant"
		_locale = _load_json_dict("res://locales/zh-Hant.json")
	elif FileAccess.file_exists("res://locales/%s.json" % raw_loc):
		_lang = raw_loc
		_locale = _load_json_dict("res://locales/%s.json" % raw_loc)
	elif FileAccess.file_exists("res://locales/%s.json" % raw_loc.replace("_", "-")):
		_lang = raw_loc.replace("_", "-")
		_locale = _load_json_dict("res://locales/%s.json" % _lang)
	else:
		_lang = "en"
		_locale = _fallback.duplicate()
	return _lang

static func current_lang() -> String:
	return _lang

static func t(key: String, args: Dictionary = {}) -> String:
	_ensure_loaded()
	var s := str(_locale.get(key, _fallback.get(key, key)))
	if not args.is_empty():
		return s.format(args)
	return s

static func _lookup(prefix: String, id: String, fallback_val: String = "") -> String:
	_ensure_loaded()
	var k := prefix + id
	if _locale.has(k):
		return str(_locale[k])
	if _fallback.has(k):
		return str(_fallback[k])
	return fallback_val if fallback_val != "" else id

static func terrain_name(code: int) -> String:
	return _lookup("terrain.", str(code))

static func object_name(code: int) -> String:
	return _lookup("obj.", str(code))

static func zone_name(code: int) -> String:
	return _lookup("zone.", str(code))

static func item_name(id: String) -> String:
	return _lookup("item.", id)

static func action_name(id: String) -> String:
	if id == "" or id == "<null>":
		return t("action.idle")
	return _lookup("action.", id)

static func action_icon(id: String) -> String:
	if id == "" or id == "<null>":
		return t("icon.action.idle")
	return _lookup("icon.action.", id, t("icon.action.default"))

static func designation_icon(id: String) -> String:
	return _lookup("icon.desig.", id, "•")

static func skill_name(id: String) -> String:
	return _lookup("skill.", id)

static func trait_name(id: String) -> String:
	return _lookup("trait.", id)

static func species_name(id: String) -> String:
	return _lookup("species.", id)

static func work_group_name(id: String) -> String:
	return _lookup("work.", id)

static func season_name(id: String) -> String:
	return _lookup("season.", id)

static func phase_name(id: String) -> String:
	return _lookup("phase.", id)

static func structure_name(id: String) -> String:
	return _lookup("structure.", id)

static func category_name(id: String) -> String:
	return _lookup("category.", id)

static func material_name(id: String) -> String:
	return _lookup("material.", id)

static func tech_name(id: String) -> String:
	return _lookup("tech.", id)

static func recipe_name(id: String) -> String:
	var k := "recipe." + id
	_ensure_loaded()
	if _locale.has(k):
		return str(_locale[k])
	if _fallback.has(k):
		return str(_fallback[k])
	return structure_name(id)

static func map_name(id: String) -> String:
	return _lookup("map.", id)

static func reason_name(id: String) -> String:
	return _lookup("reason.", id)

static func incident_name(id: String) -> String:
	return _lookup("incident.", id)

static func source_name(id: String) -> String:
	return _lookup("source.", id)

static func weapon_name(id: String) -> String:
	var k := "weapon." + id
	_ensure_loaded()
	if _locale.has(k):
		return str(_locale[k])
	if _fallback.has(k):
		return str(_fallback[k])
	return item_name(id)

static func hostile_name(id: String) -> String:
	return _lookup("hostile.", id)

static func background_name(id: String) -> String:
	return _lookup("background.", id)

static func biome_name(id: String) -> String:
	return _lookup("biome.", id)

static func menu_label(id: String) -> String:
	return _lookup("menu.", id)

static func room_name(label_key: String) -> String:
	if label_key == "" or label_key == "<null>":
		return ""
	var id := label_key.trim_prefix("room.")
	return _lookup("room.", id)

static func personality_text(raw: String) -> String:
	if raw == "" or raw == "<null>":
		return ""
	var parts := raw.split(",")
	var out: Array[String] = []
	for p in parts:
		var token := p.strip_edges()
		if token == "":
			continue
		out.append(_lookup("personality.", token))
	var sep := t("ui.research.list_sep")
	return sep.join(out)

static func mood_source_name(key: String) -> String:
	var id := key.trim_prefix("mood.")
	return _lookup("mood.", id)

static func weather_name(id: String) -> String:
	return _lookup("weather.", id)

static func condition_name(id: String) -> String:
	return _lookup("condition.", id)

static func body_part_name(id: String) -> String:
	return _lookup("body_part.", id)

static func medical_policy_name(id: String) -> String:
	return _lookup("medical_policy.", id)

static func animal_name(id: String) -> String:
	return _lookup("animal.", id)

static func demand_name(id: String) -> String:
	return _lookup("demand.", id)

static func faction_name(id: String) -> String:
	return _lookup("faction.", id)

static func warehouse_cat_name(id: String) -> String:
	return _lookup("warehouse_cat.", id)

static func schedule_name(id: String) -> String:
	return _lookup("schedule.", id)

static func schedule_icon(id: String) -> String:
	return _lookup("icon.sched.", id, "?")

static func era_name(tier: int) -> String:
	var k := "era." + str(tier)
	_ensure_loaded()
	if _locale.has(k):
		return str(_locale[k])
	if _fallback.has(k):
		return str(_fallback[k])
	return t("era.fallback", {"tier": tier})

static func death_cause_text(cause: String, detail: String = "") -> String:
	var c := "unknown" if (cause == "" or cause == "<null>") else cause
	var base := _lookup("death.cause.", c, t("death.cause.unknown"))
	if detail != "" and detail != "<null>":
		var det := _lookup("death.detail.", detail)
		return t("death.cause_fmt", {"base": base, "detail": det})
	return base

static func death_cause_short(cause: String) -> String:
	var c := "unknown" if (cause == "" or cause == "<null>") else cause
	return _lookup("death.short.", c, t("death.short.unknown"))

static func ai_rationale_text(s: String) -> String:
	var low := s.to_lower()
	if low.contains("offline/fallback") or low.contains("mock direction") \
			or low.contains("ai disabled") or low == "fallback":
		return t("ai.rationale.fallback")
	if low.contains("10061") or low.contains("connection refused"):
		return t("ai.rationale.offline")
	return s

static func translate_core_error(err: String) -> String:
	var low := err.to_lower()
	if low.begins_with("nothing to "):
		var rest := err.substr(11)
		var kind := rest.get_slice(" at ", 0).strip_edges()
		return t("err.nothing_to_do", {"kind": action_name("core:" + kind)})
	if low.contains("need tech") or low.contains("requires tech") or low.contains("not unlocked"):
		return t("err.need_tech")
	if low.contains("carrying furniture"):
		return t("err.carrying_furniture")
	if low.contains("remote ordering needs"):
		return t("err.comms_required")
	if low.contains("not available"):
		return t("err.pawn_unavailable")
	if low.contains("not enough") or low.contains("insufficient"):
		return t("err.not_enough_stock")
	if low.contains("no space"):
		return t("err.no_space")
	if low.contains("blocked"):
		return t("err.blocked")
	return err
