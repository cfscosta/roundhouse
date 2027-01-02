// JVM primitives for the compiled Ruby library.
package roundhouse.shared

import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
import roundhouse.Db
import roundhouse.rhStrAt

class ModelDescriptor<M>(
    val _tableSql: String,
    val _columnsSql: String,
    val tableName: String,
    val schemaColumns: List<String>,
    val _hydrateAll: (String) -> MutableList<M>
) {
    val primaryKey = "id"
    val paths = mutableMapOf<String, MutableList<MutableList<String>>>()
    val loaders = mutableMapOf<String, (List<M>) -> Unit>()
    lateinit var build: (MutableMap<String, Any?>) -> M
    lateinit var persist: (M) -> M

    fun _joinTail(name: String) = paths[name]?.let { AssociationPath.render(it) }
    fun decodePlucked(name: String, value: Long?) = value
    fun preloadAssociations(rows: MutableList<M>, names: List<String>): MutableList<M> {
        for (name in names) loaders.getValue(name)(rows)
        return rows
    }

    // The closed write contract excludes optimistic locking.
    val _lockColumn = ""
    val _lockBumpSql: String get() = error("locking not supported")
    fun _writtenSql(key: String, value: Any?): String {
        require(key in schemaColumns)
        return if (value == null) "NULL" else ActiveRecord.escapeValue(value)
    }
}

// Ruby clone shares reference fields until the source method detaches them.
open class ShallowClone<T : Any> : Cloneable {
    @Suppress("UNCHECKED_CAST")
    public override fun clone(): T = super.clone() as T
}

private fun <T> rhListAt(list: List<T>, index: Long): T? {
    val size = list.size.toLong()
    val at = if (index < 0L) size + index else index
    return if (at in 0L until size) list[at.toInt()] else null
}

private fun <T> List<T>.anyPred(test: (T) -> Boolean) = any(test)
private val String.inspect: String get() = org.json.JSONObject.quote(this)
// A Ruby Array | Hash guard cannot smart-cast to either collection on the JVM.
private fun rhEmpty(value: Any?): Boolean = when (value) {
    is List<*> -> value.isEmpty()
    is Map<*, *> -> value.isEmpty()
    is String -> value.isEmpty()
    else -> error("expected collection")
}

private object SqlNull
private object ActiveRecord {
    fun adapter() = this
    fun quoteColumnName(name: String) = "\"" + name.replace("\"", "\"\"") + "\""
    fun escapeValue(value: Any?): String = when (value) {
        SqlNull -> "NULL"
        is Long -> Db.escapeInt(value)
        is Int -> Db.escapeInt(value.toLong())
        is Double -> Db.escapeFloatOpt(value.also { require(it.isFinite()) })
        is String -> Db.escapeString(value)
        is Boolean -> Db.escapeBool(value)
        else -> error("expected a non-null scalar")
    }
    fun selectRows(sql: String) = readRows(sql) { mapOf("n" to Db.columnInt(it, 0).toString()) }
    fun selectIntegerRows(sql: String) = readRows(sql) { mapOf("value" to Db.columnIntOpt(it, 0)) }
    fun executeDdl(sql: String) = Db.exec(sql)
    val changes get() = Db.changes()
}

private inline fun <T> readRows(sql: String, read: (Long) -> T): MutableList<T> {
    val stmt = Db.prepare(sql)
    try {
        val rows = mutableListOf<T>()
        while (Db.stepPred(stmt)) rows.add(read(stmt))
        return rows
    } finally {
        Db.finalize(stmt)
    }
}

class Subquery(private val sql: String) {
    fun toSubquerySql() = sql
}

// Kotlin callers can supply read-only lists. The compiled Ruby Array contract
// always uses a MutableList, including a failed key cast (the empty IN list).
private fun conditions(values: Map<String, Any?>): MutableMap<String, Any?> =
    values.mapValuesTo(mutableMapOf()) { (_, v) -> if (v is List<*> && v !is MutableList<*>) v.toMutableList() else v }

fun <M> Relation<M>.where(values: Map<String, Any?>) = filterHash(conditions(values), mutableListOf())
fun <M> Relation<M>.whereNot(values: Map<String, Any?>) = excludeHash(conditions(values), mutableListOf())
fun <M> Relation<M>.select(column: String) = Subquery(selectSymbols(mutableListOf(column)).toSubquerySql())
fun <M> Relation<M>.whereSubquery(column: String, query: Subquery) =
    filterSubquery(mutableMapOf(column to query), mutableListOf())
fun <M> Relation<M>.whereNotSubquery(column: String, query: Subquery) =
    excludeSubquery(mutableMapOf(column to query), mutableListOf())
fun <M> Relation<M>.whereSql(sql: String, args: List<Long>) = where(sql, args.toMutableList<Any?>())
fun <M> Relation<M>.whereValues(sql: String, args: List<Any?>) = where(sql, args.toMutableList())
fun <M> Relation<M>.havingSql(sql: String, args: List<Long>) = having(sql, args.toMutableList<Any?>())
fun <M> Relation<M>.havingValues(sql: String, args: List<Any?>) = having(sql, args.toMutableList())
fun <M> Relation<M>.groupColumn(column: String) = group(mutableListOf(column))
private fun checkedDirection(value: String) = value.also { require(it == "ASC" || it == "DESC") }
fun <M> Relation<M>.orderColumn(column: String, direction: String) = orderSql(columnOrder(column, checkedDirection(direction)))
fun <M> Relation<M>.reorderColumn(column: String, direction: String) = reorderSql(columnOrder(column, checkedDirection(direction)))
fun <M> Relation<M>.orderKey(direction: String) = orderSql(keyOrder(checkedDirection(direction)))
fun <M> Relation<M>.whereFrom(column: String, start: Long) =
    whereSql(boundsSql(qualifiedColumnSql(column), start.toString(), null, false), emptyList())

// The binder supplies the result type, including nullability on outer joins.
internal inline fun <reified T> column(stmt: Long, index: Long): T = when (T::class) {
    Long::class -> Db.columnIntOpt(stmt, index)
    String::class -> Db.columnTextOpt(stmt, index)
    Boolean::class -> Db.columnBoolOpt(stmt, index)
    Double::class -> Db.columnFloatOpt(stmt, index)
    else -> error("unsupported projection")
} as T

internal fun <T> Relation<*>.readFields(vararg names: String, read: (Long) -> T): MutableList<T> {
    if (nullRelationPred()) return mutableListOf()
    val columns = names.mapTo(mutableListOf()) { predicateColumnSql(it) }
    return readRows(pluckProjectionSql(columns), read)
}
internal inline fun <reified T> Relation<*>.pluck(name: String) =
    readFields(name) { column<T>(it, 0) }
internal inline fun <reified A, reified B> Relation<*>.pluck2(a: String, b: String) =
    readFields(a, b) { Pair(column<A>(it, 0), column<B>(it, 1)) }
internal inline fun <reified A, reified B, reified C> Relation<*>.pluck3(a: String, b: String, c: String) =
    readFields(a, b, c) { Triple(column<A>(it, 0), column<B>(it, 1), column<C>(it, 2)) }
val Relation<*>.ids: MutableList<Long> get() = pluck(model.primaryKey)

internal fun <M> loadEdge(parents: List<List<Long>>, key: String, filter: (Map<String, Any?>) -> Relation<M>,
                         fk: (M) -> Long?): List<MutableList<M>> {
    val ids = parents.flatten().distinct()
    val byKey = if (ids.isEmpty()) emptyMap() else filter(mapOf(key to ids)).toA().groupBy(fk)
    return parents.map { keys -> keys.flatMapTo(mutableListOf()) { byKey[it].orEmpty() } }
}

// Keep failed scalar conversions distinct from an explicit nil (IS NULL).
private val decimal = Regex("""^[\x09-\x0D ]*([+-]?[0-9](?:_?[0-9])*+)""")
private fun integerInput(value: Any?, explicit: Boolean, bind: Boolean = false): Any {
    if (explicit && value != null && value !is String && value !is Number) {
        throw roundhouse.NoMethodError("undefined method 'to_i' for ${value.javaClass.simpleName}")
    }
    if (value is Double || value is Float) {
        val real = (value as Number).toDouble()
        require(real.isFinite()) { "cannot convert non-finite value to integer" }
        // Long.MAX_VALUE rounds up to 2^63 as a Double, so the upper bound is exclusive.
        if (real >= Long.MIN_VALUE.toDouble() && real < -Long.MIN_VALUE.toDouble()) return real.toLong()
        return if (bind) real else mutableListOf<Any?>()
    }
    val digits = when (value) {
        null -> return 0L
        is Boolean -> return if (value) 1L else 0L
        is Number -> value.toString()
        is String -> decimal.find(value)?.groupValues?.get(1)?.replace("_", "")
        else -> null
    } ?: return if (explicit) 0L else SqlNull
    digits.toLongOrNull()?.let { return it }
    val real = digits.toDoubleOrNull() ?: return SqlNull
    return if (bind) real.coerceIn(-Double.MAX_VALUE, Double.MAX_VALUE) else mutableListOf<Any?>()
}

private fun predicate(input: Any?, cast: (Any) -> Any): Any? {
    if (input == null) return null
    if (input !is List<*>) return cast(input)
    var items: List<*> = input
    var hasNil = false
    while (true) {
        val values = items.filterNotNull()
        hasNil = hasNil || values.size != items.size
        val nested = values.singleOrNull() as? List<*>
        if (nested != null) {
            items = nested
            continue
        }
        val converted = values.map(cast)
        val kept = converted.filterTo(mutableListOf<Any?>()) { it !== SqlNull && it !is List<*> }
        if (kept.isEmpty() && (SqlNull in converted || values.size > 1)) kept.add(SqlNull)
        if (hasNil) kept.add(null)
        return kept
    }
}

fun QueryParameter.Companion.integer(value: Any?) = predicate(value) { integerInput(it, false) }
fun QueryParameter.Companion.integerKey(value: Any?) = integerInput(value, true)
fun QueryParameter.Companion.integerBind(value: Any?) = integerInput(value, true, true)
fun QueryParameter.Companion.boolean(value: Any?) = predicate(value) { ActiveSupport.castBoolean(it) ?: SqlNull }

// Java 17 can print more digits than needed (1e23 becomes 9.999999999999999E22).
// Round the exact value, never an already rounded decimal, as in ingest::schema::ruby_float.
private fun shortestDecimal(value: Number): BigDecimal {
    val exact = BigDecimal(value.toDouble())
    fun matches(n: BigDecimal) = if (value is Float) n.toFloat() == value else n.toDouble() == value.toDouble()

    // At most 9 (Float) or 17 (Double) significant digits round-trip.
    val maxDigits = if (value is Float) 9 else 17
    var best = exact.round(MathContext(maxDigits, RoundingMode.HALF_EVEN)).stripTrailingZeros()
    while (best.precision() > 1) {
        val digits = best.precision() - 1
        val nearest = exact.round(MathContext(digits, RoundingMode.HALF_EVEN))
        if (matches(nearest)) {
            best = nearest.stripTrailingZeros()
        } else {
            // Powers of two have a wider interval away from zero.
            val away = exact.round(MathContext(digits, RoundingMode.UP))
            return if (matches(away)) away.stripTrailingZeros() else best
        }
    }
    return best
}

private fun floatText(value: Number): String {
    if (value.toDouble() == 0.0 || !value.toDouble().isFinite()) return value.toString()
    val decimal = shortestDecimal(value)
    val exponent = decimal.precision() - decimal.scale() - 1
    val scientific = exponent < -4 || (exponent >= 15 && decimal.scale() <= 0)
    val mantissa = if (scientific) decimal.scaleByPowerOfTen(-exponent) else decimal
    val digits = mantissa.toPlainString() + if (mantissa.scale() <= 0) ".0" else ""
    if (!scientific) return digits
    val sign = if (exponent < 0) "-" else "+"
    return digits + "e" + sign + kotlin.math.abs(exponent).toString().padStart(2, '0')
}

// JVM collection rendering is not Ruby's Array/Hash#to_s. Fail before
// executing a different predicate for a nested request parameter.
fun QueryParameter.Companion.text(value: Any?): String {
    require(value == null || value is String || value is Number || value is Boolean) {
        "expected a scalar query parameter for to_s"
    }
    if (value is Float || value is Double) return floatText(value as Number)
    return value?.toString() ?: ""
}
