package app.ledgera.shell

import java.util.PriorityQueue
import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Delay
import kotlinx.coroutines.DisposableHandle
import kotlinx.coroutines.InternalCoroutinesApi

/** Runs coroutines on the test thread; [advance] moves its clock and runs what became due. */
@OptIn(InternalCoroutinesApi::class)
internal class ManualTime : CoroutineDispatcher(), Delay {
    private class Task(val at: Long, val order: Long, val run: () -> Unit)

    private val tasks = PriorityQueue(compareBy<Task>({ it.at }, { it.order }))
    private var now = 0L
    private var order = 0L

    override fun dispatch(context: CoroutineContext, block: Runnable) {
        tasks += Task(now, order++) { block.run() }
    }

    override fun scheduleResumeAfterDelay(timeMillis: Long, continuation: CancellableContinuation<Unit>) {
        tasks += Task(now + timeMillis, order++) {
            with(continuation) { resumeUndispatched(Unit) }
        }
    }

    override fun invokeOnTimeout(timeMillis: Long, block: Runnable, context: CoroutineContext): DisposableHandle {
        val task = Task(now + timeMillis, order++) { block.run() }
        tasks += task
        return DisposableHandle { tasks.remove(task) }
    }

    fun advance(millis: Long) {
        val end = now + millis
        while (true) {
            val next = tasks.peek()?.takeIf { it.at <= end } ?: break
            tasks.remove()
            now = next.at
            next.run()
        }
        now = end
    }
}
