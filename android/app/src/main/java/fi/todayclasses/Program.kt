package fi.todayclasses

import java.io.File
import java.util.concurrent.ExecutionException
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import kotlin.concurrent.thread

/** Starts a program and waits for its output, but never longer than allowed. */
object Program {
    /**
     * What [command] writes, or null if it isn't ready within [seconds] and was stopped. Also stops
     * it when the thread is interrupted. Input and output are handled meanwhile in threads of their
     * own, because a program that hangs would otherwise block here before the time is even looked at.
     */
    fun run(command: List<String>, env: Map<String, String>, input: String, seconds: Long): String? {
        val p = ProcessBuilder(command).redirectError(File("/dev/null")).apply { environment().putAll(env) }.start()
        try {
            thread { runCatching { p.outputStream.use { it.write(input.toByteArray()) } } }
            val output = FutureTask { p.inputStream.bufferedReader().readText() }
            thread { output.run() }
            return output.get(seconds, TimeUnit.SECONDS)
        } catch (_: TimeoutException) {
            return null
        } catch (e: ExecutionException) {
            throw e.cause ?: e
        } finally {
            p.destroyForcibly()
        }
    }
}
