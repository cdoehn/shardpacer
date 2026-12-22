package probe
import org.junit.Test
import org.junit.Assert.assertEquals
class KotlinTest {
    @Test fun sameName() { assertEquals(42, 7*6) }
    @Test fun intentionalFailure() { assertEquals("intentional-107",43,42) }
}
