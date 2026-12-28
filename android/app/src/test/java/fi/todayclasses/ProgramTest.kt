package fi.todayclasses

import java.io.IOException
import kotlin.concurrent.thread
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class ProgramTest {
    private fun sh(script: String, input: String = "", seconds: Long = 5) = Program.run(listOf("/bin/sh", "-c", script), mapOf("NAME" to "ä"), input, seconds)
    private fun <T> within(millis: Long, block: () -> T): T {
        val began = System.nanoTime()
        return block().also { assertTrue("took too long", (System.nanoTime() - began) / 1_000_000 < millis) }
    }

    @Test
    fun givesInputAndOutput() {
        assertEquals("in:ä", sh("printf %s: \"in\"; cat", "ä"))
        assertEquals("ä", sh("printf %s \"\$NAME\"; echo noise >&2; exit 3"))
        // More than fits in a pipe, both ways, and input that nobody reads.
        val much = "x".repeat(1_000_000)
        assertEquals(much, sh("cat", much))
        assertEquals("ok", sh("printf ok", much))
    }

    @Test
    fun stopsAHangingProgram() {
        within(4000) { assertNull(sh("exec sleep 30", seconds = 1)) }
        within(4000) { assertNull(sh("printf half; exec sleep 30", seconds = 1)) }
    }

    @Test
    fun stopsWhenInterrupted() {
        var stopped = false
        val t = thread { try { sh("exec sleep 30", seconds = 30) } catch (_: InterruptedException) { stopped = true } }
        Thread.sleep(300)
        t.interrupt()
        t.join(3000)
        assertTrue(stopped)
    }

    @Test
    fun saysWhenItCannotStart() {
        try {
            Program.run(listOf("/nowhere/program"), emptyMap(), "", 1)
            fail()
        } catch (_: IOException) {
        }
    }
}
