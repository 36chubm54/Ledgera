package app.ledgera.shortcuts

class ShortcutDispatcher(
    val registry: ShortcutRegistry = ShortcutRegistry(),
) {
    fun dispatch(
        stroke: ShortcutStroke,
        context: ShortcutContext,
        rawKey: String? = null,
        trace: ShortcutTraceSink = {},
        onFailure: (String) -> Unit = {},
        action: (ShortcutBinding, ShortcutStroke) -> Boolean,
    ): Boolean {
        val binding = registry.resolve(stroke, context)
        if (binding == null) {
            trace(ShortcutTraceEntry(rawKey, stroke, context, null, handled = false, handledBy = "dispatcher"))
            return false
        }
        return try {
            val handled = action(binding, stroke)
            if (!handled) {
                val failure = "${binding.id} is not available in the current state"
                trace(ShortcutTraceEntry(rawKey, stroke, context, binding, handled = false, failure = failure, handledBy = "dispatcher"))
                onFailure(failure)
            } else {
                trace(ShortcutTraceEntry(rawKey, stroke, context, binding, handled = true, handledBy = "dispatcher"))
            }
            handled
        } catch (error: Throwable) {
            val failure = "${error::class.simpleName ?: "Unknown"} while handling ${binding.id}"
            trace(ShortcutTraceEntry(rawKey, stroke, context, binding, handled = false, failure = failure, handledBy = "dispatcher"))
            onFailure(failure)
            false
        }
    }

    fun traceUnmapped(
        rawKey: String?,
        context: ShortcutContext,
        trace: ShortcutTraceSink = {},
    ): Boolean {
        trace(ShortcutTraceEntry(rawKey, stroke = null, context = context, binding = null, handled = false, handledBy = "unmapped"))
        return false
    }
}
