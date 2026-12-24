# frozen_string_literal: true
# kt-paperclip's `storage: :s3`, over `runtime/gems/aws_sdk_s3`: where `storing.rb` puts, reads and deletes an attachment's
# files, and what its URLs need of the bucket. Shipped only for an app with such an attachment.
module Paperclip
  class Attachment
    def exists?(style_name = nil)
      return false unless file?
      return File.exist?(path(style_name).to_s) unless s3?
      _object(path(style_name).to_s).exists?
    rescue Aws::Errors::ServiceError
      false
    end

    def expiring_url(time = 3600, style_name = nil)
      return url(style_name) if !s3? || path(style_name).nil?
      given = @options[:s3_url_options]
      given = given.call(@instance) if given.respond_to?(:call)
      given ||= {}
      _object(path(style_name).to_s).presigned_url(:get, { expires_in: time }.merge(given))
    end

    def s3_region
      found = _called(@options[:s3_region])
      found = _credential(:s3_region) if found.nil?
      found.to_s
    end

    # A Symbol or a String for every style, or one by style.
    def s3_permissions(style = nil)
      given = _by_style(@options[:s3_permissions], style)
      given = given.call(self, _style(style)) if given.respond_to?(:call)
      given.nil? ? "public-read" : given.to_s
    end

    def _by_style(given, style)
      return given unless given.is_a?(Hash)
      given[_style(style).to_s.to_sym] || given[:default]
    end

    def _put_object(style, data)
      options = { content_type: style == "original" ? _original_type(data) : Paperclip.detect("style.#{_extension(style)}", data), body: data }
      options[:acl] = s3_permissions(style) unless @options[:s3_acl_enabled] == false
      storage_class = _by_style(@options[:s3_storage_class], style)
      options[:storage_class] = storage_class.to_s unless storage_class.nil?
      encryption = @options[:s3_server_side_encryption]
      options[:server_side_encryption] = encryption.to_s unless encryption.nil? || encryption == false || encryption == ""
      metadata = {}
      (@options[:s3_metadata] || {}).each { |name, value| metadata[name.to_s] = value }
      headers = @options[:s3_headers]
      headers = headers.call(@instance) if headers.respond_to?(:call)
      (headers || {}).each do |name, value|
        if name.to_s.downcase.start_with?("x-amz-meta-")
          metadata[name.to_s.downcase.delete_prefix("x-amz-meta-")] = value
        else
          options[name.to_s.downcase.delete_prefix("x-amz-").tr("-", "_").to_sym] = value
        end
      end
      options[:metadata] = metadata unless metadata.empty?
      # In the bucket picked for the record as it is now.
      Aws::S3::Object.new(bucket_name.to_s, path(style).to_s.delete_prefix("/"), client: _s3_client).put(options)
      nil
    end

    # The column tells of the file that was given, not of one a style of `original` has made of it.
    def _original_type(data)
      return Paperclip.detect("original.#{@converted}", data) unless @converted.to_s == ""
      kept = content_type.to_s
      kept == "" ? Paperclip.detect(original_filename.to_s, data) : kept
    end

    def _get_object(style)
      _object(path(style).to_s).get.body.read.to_s
    end

    # An object S3 will not delete is left, as the gem leaves it.
    def _delete_object(key)
      _object(key).delete
      nil
    rescue Aws::Errors::ServiceError
      nil
    end

    # In the bucket of the first look, kept: a deletion comes after the columns a lambda picks it by are empty.
    def _object(key)
      @s3_bucket_name ||= bucket_name.to_s
      Aws::S3::Object.new(@s3_bucket_name, key.delete_prefix("/"), client: _s3_client)
    end

    def _s3_client
      @s3_client ||= _new_s3_client
    end

    def _new_s3_client
      options = { region: s3_region }
      [:access_key_id, :secret_access_key, :credentials].each do |key|
        found = _credential(key)
        options[key] = found unless found.nil?
      end
      (@options[:s3_options] || {}).each { |key, value| options[key] = value }
      Aws::S3::Client.new(options)
    end
  end
end
