package com.dibillsion.app

import com.dibillsion.core.HttpRequest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress
import java.net.ServerSocket
import kotlin.concurrent.thread

class SyncTransportTest {
    /** The server turns away apps that don't say which version they are (ADR 0012). */
    @Test
    fun sendsTheClientVersionAndReturnsErrorBodies() {
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            var head = emptyList<String>()
            val answering = thread {
                server.accept().use { s ->
                    head = s.getInputStream().bufferedReader().lineSequence().takeWhile { it.isNotEmpty() }.toList()
                    s.getOutputStream().write("HTTP/1.1 426 Upgrade Required\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".toByteArray())
                }
            }
            val res = SyncTransport("http://127.0.0.1:${server.localPort}")
                .request(HttpRequest("GET", "/v1/x", null, null, 5u, 7u))
            answering.join()
            assertEquals(426 to "{}", res.status.toInt() to res.body)
            assertTrue(head.toString(), head.any { it.equals("X-DiBill-Client: 7", ignoreCase = true) })
        }
    }
}
