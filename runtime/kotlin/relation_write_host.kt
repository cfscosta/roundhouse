
class ActiveRecordError(message: String) : RuntimeException(message)
enum class TransactionOutcome {
    COMMIT, ROLLBACK;
    companion object {
        fun commit() = COMMIT
        fun rollback() = ROLLBACK
    }
}
class BatchWrites<M>(private val rows: Relation<M>, private val size: Long) {
    fun updateAll(values: MutableMap<String, Any?>) = rows.writeInBatches(size, values, false)
    fun deleteAll() = rows.writeInBatches(size, mutableMapOf(), true)
}
fun <M> Relation<M>.inBatches(size: Long) = BatchWrites(this, size)
