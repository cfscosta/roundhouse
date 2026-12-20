# The `respond_to` shapes `tests/respond_to_nested_arms.rs` runs, and the
# SAME file `oracle.rb` runs under actionpack 8.1: arms registered from
# inside other code, which Rails records as the block runs and negotiates
# only after it has returned.
class ProbesController < ApplicationController
  skip_forgery_protection
  layout false

  # Arms inside a block that runs once (a transaction's shape).
  def in_block
    respond_to do |format|
      [1].each do |_i|
        @note = "inside"
        format.html { render html: "html #{@note}" }
        format.json { render json: { note: @note } }
      end
    end
  end

  # The block raises before its arms; the rescue registers its own.
  def rescued
    respond_to do |format|
      [1].each do |_i|
        raise ArgumentError, "boom"
        format.html { render html: "never" }
      end
      format.html { render html: "html ok" }
    rescue ArgumentError
      format.html { render html: "html rescued" }
      format.json { render json: { error: "rescued" }, status: :unprocessable_entity }
    end
  end

  # A loop registers html twice: the first registration wins, and its
  # block reads the ivar as it is when the arm runs.
  def first_wins
    respond_to do |format|
      [1, 2].each do |i|
        @last = i
        if i == 1
          format.html { render html: "first #{@last}" }
        else
          format.html { render html: "second #{@last}" }
        end
      end
    end
  end

  # Registration order, not source order: json registers first.
  def registration_order
    respond_to do |format|
      %w[json html].each do |f|
        if f == "html"
          format.html { render html: "html arm" }
        else
          format.json { render json: { arm: "json" } }
        end
      end
    end
  end

  # A modifier `if` beside a direct arm.
  def conditional
    wanted = true
    respond_to do |format|
      format.html { render html: "html conditional" }
      format.json { render json: { kind: "conditional" } } if wanted
    end
  end

  # An `if` beside a direct arm, registering only on one path.
  def branch_beside
    respond_to do |format|
      format.json { render json: { kind: "direct" } }
      if params[:none].nil?
        format.html { render html: "html branch" }
      end
    end
  end

  # A block that never runs registers nothing: UnknownFormat.
  def none_registered
    respond_to do |format|
      [].each do |_i|
        format.html { render html: "never" }
      end
    end
  end

  # Two statements that each register on some paths: the request sees what both registered.
  def two_conditionals
    first = false
    second = true
    respond_to do |format|
      if first
        format.html { render html: "html first" }
      end
      if second
        format.json { render json: { from: "second" } }
      end
    end
  end

  # A local the arm assigns itself, and a nested block's own parameter shadowing the iterator's.
  def arm_locals
    respond_to do |format|
      [1].each do |i|
        @seen = i
        format.html do
          text = "html #{@seen}"
          render html: [text].map { |i| i.to_s }.join
        end
      end
    end
  end
end
