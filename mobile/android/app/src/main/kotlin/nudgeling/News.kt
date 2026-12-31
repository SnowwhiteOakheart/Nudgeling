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
    /** Nobody is in the room. */
    val isAway: Boolean,
    val home: Home,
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
                isAway = all.optBoolean("is_away"),
                home = Home.of(all.getJSONObject("home")),
            )
        }
    }
}

/** What is known of the user's computer, as `Home::news` in Rust tells it. */
internal data class Home(
    val isPaired: Boolean,
    val isPairing: Boolean,
    val isConnected: Boolean,
    val computer: String,
    /** `home` (on the computer), `here` or `elsewhere`. */
    val place: String,
    val canCome: Boolean,
    val isComing: Boolean,
    /** 0..1 while its figure comes over. */
    val progress: Float?,
    val thinks: Boolean,
    val speaks: Boolean,
    /** The computer would understand what the microphone hears. */
    val canListen: Boolean,
    /** The microphone is open. */
    val isListening: Boolean,
    /** `nobody_there`, `wrong_code`, `no_space` or `no_figure`. */
    val problem: String?,
    val lines: List<Line>,
) {
    data class Line(val isUser: Boolean, val text: String)

    companion object {
        fun of(all: JSONObject): Home {
            val lines = all.getJSONArray("lines")
            return Home(
                isPaired = all.getBoolean("is_paired"),
                isPairing = all.getBoolean("is_pairing"),
                isConnected = all.getBoolean("is_connected"),
                computer = all.getString("computer"),
                place = all.getString("place"),
                canCome = all.getBoolean("can_come"),
                isComing = all.getBoolean("is_coming"),
                progress = if (all.isNull("progress")) null else all.getDouble("progress").toFloat(),
                thinks = all.getBoolean("thinks"),
                speaks = all.getBoolean("speaks"),
                canListen = all.getBoolean("can_listen"),
                isListening = all.getBoolean("is_listening"),
                problem = if (all.isNull("problem")) null else all.getString("problem"),
                lines = List(lines.length()) {
                    val line = lines.getJSONObject(it)
                    Line(line.getBoolean("is_user"), line.getString("text"))
                },
            )
        }
    }
}
