package nudgeling

import org.json.JSONObject

/** How the figure is, as `Life::news` in Rust tells it. */
internal data class News(
    /** 0..1, in the order of [NEEDS]. */
    val needs: List<Float>,
    val feeling: String,
    val wish: String?,
    val bond: String,
    val days: Int,
    /** 0..1 to the next step of the bond. */
    val progress: Float,
    val isAsleep: Boolean,
    /** What it said last. */
    val line: String,
) {
    companion object {
        val NEEDS = listOf("rest", "food", "closeness", "play", "curiosity")

        fun of(json: String): News {
            val all = JSONObject(json)
            val needs = all.getJSONObject("needs")
            val bond = all.getJSONObject("bond")
            return News(
                needs = NEEDS.map { needs.getInt(it) / 100f },
                feeling = all.getString("feeling"),
                wish = if (all.isNull("wish")) null else all.getString("wish"),
                bond = bond.getString("title"),
                days = bond.getInt("days"),
                progress = bond.optDouble("progress", 1.0).toFloat(),
                isAsleep = all.getBoolean("is_asleep"),
                line = all.getString("line"),
            )
        }
    }
}
