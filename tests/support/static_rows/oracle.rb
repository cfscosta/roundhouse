# Writes `ruby.txt`: what these files answer in plain Ruby with ActiveSupport.
require_relative "../rails_oracle"
RailsOracle.activate("activesupport")
require "active_support/all"
%w[static_base plan probe].each { |file| load File.join(__dir__, "#{file}.rb") }
File.write(File.join(__dir__, "ruby.txt"), LINES.join("\n") + "\n")
