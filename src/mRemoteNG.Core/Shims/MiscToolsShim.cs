// Shim Linux (Moskito) : sous-ensemble portable de mRemoteNG.Tools.MiscTools.
// Les parties WinForms/MySql (PasswordDialog, TakeScreenshot, DB*) sont exclues.
using System;
using System.ComponentModel;
using System.ComponentModel.Design;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Security;
using mRemoteNG.App;
using mRemoteNG.Messages;
using mRemoteNG.Resources.Language;

namespace mRemoteNG.Tools
{
    public static class MiscTools
    {
        public static Icon GetIconFromFile(string FileName)
        {
            try
            {
                if (File.Exists(FileName))
                {
                    // Extraire une icône d'un binaire est une API Windows ; renvoie null sur Linux.
                    return Icon.ExtractAssociatedIcon(FileName);
                }
                return null;
            }
            catch (Exception ex)
            {
                Runtime.MessageCollector.AddMessage(MessageClass.WarningMsg,
                    "GetIconFromFile failed (Tools.Misc)" + Environment.NewLine + ex.Message, true);
                return null;
            }
        }

        public static bool GetBooleanValue(object dataObject)
        {
            Type type = dataObject.GetType();

            if (type == typeof(bool))
            {
                return (bool)dataObject;
            }
            if (type == typeof(string))
            {
                return (string)dataObject == "1";
            }
            if (type == typeof(sbyte))
            {
                return (sbyte)dataObject == 1;
            }

            Runtime.MessageCollector.AddMessage(MessageClass.ErrorMsg,
                $"Conversion of object to boolean failed because the type, {type}, is not handled.");
            return false;
        }

        public static string GetExceptionMessageRecursive(Exception ex)
        {
            return GetExceptionMessageRecursive(ex, Environment.NewLine);
        }

        private static string GetExceptionMessageRecursive(Exception ex, string separator)
        {
            string message = ex.Message;
            if (ex.InnerException == null) return message;
            string innerMessage = GetExceptionMessageRecursive(ex.InnerException, separator);
            message = string.Join(separator, message, innerMessage);
            return message;
        }

        public class EnumTypeConverter(Type type) : EnumConverter(type)
        {
            private readonly Type _enumType = type;

            public override bool CanConvertTo(ITypeDescriptorContext context, Type destType)
            {
                return destType == typeof(string);
            }

            public override object ConvertTo(ITypeDescriptorContext context, CultureInfo culture, object value, Type destType)
            {
                if (value == null) return string.Empty;

                string enumName = Enum.GetName(_enumType, value);
                if (enumName == null)
                {
                    throw new ArgumentException("Invalid enum value provided.");
                }

                System.Reflection.FieldInfo fi = _enumType.GetField(enumName);
                if (fi == null)
                {
                    throw new ArgumentException("FieldInfo could not be retrieved for the provided enum value.");
                }

                DescriptionAttribute dna = (DescriptionAttribute)Attribute.GetCustomAttribute(fi, typeof(DescriptionAttribute));
                return dna?.Description ?? value.ToString() ?? string.Empty;
            }

            public override bool CanConvertFrom(ITypeDescriptorContext context, Type srcType)
            {
                return srcType == typeof(string);
            }

            public override object ConvertFrom(ITypeDescriptorContext context, CultureInfo culture, object value)
            {
                if (value is string stringValue)
                {
                    foreach (System.Reflection.FieldInfo fi in _enumType.GetFields())
                    {
                        DescriptionAttribute dna = (DescriptionAttribute)Attribute.GetCustomAttribute(fi, typeof(DescriptionAttribute));

                        if (dna != null && string.Equals(stringValue, dna.Description, StringComparison.Ordinal))
                        {
                            return Enum.Parse(_enumType, fi.Name);
                        }
                    }

                    return Enum.Parse(_enumType, stringValue);
                }

                throw new ArgumentNullException(nameof(value), "Value cannot be null.");
            }
        }

        public class YesNoTypeConverter : TypeConverter
        {
            public override bool CanConvertFrom(ITypeDescriptorContext context, Type sourceType)
            {
                return sourceType == typeof(string) || base.CanConvertFrom(context, sourceType);
            }

            public override bool CanConvertTo(ITypeDescriptorContext context, Type destinationType)
            {
                return destinationType == typeof(string) || base.CanConvertTo(context, destinationType);
            }

            public override object ConvertFrom(ITypeDescriptorContext context, CultureInfo culture, object value)
            {
                if (value is not string stringValue)
                {
                    return value != null
                        ? base.ConvertFrom(context, culture, value)
                        : throw new ArgumentNullException(nameof(value), "Value cannot be null.");
                }

                if (string.Equals(stringValue, Language.Yes, StringComparison.CurrentCultureIgnoreCase))
                {
                    return true;
                }

                if (string.Equals(stringValue, Language.No, StringComparison.CurrentCultureIgnoreCase))
                {
                    return false;
                }

                throw new Exception("Values must be \"Yes\" or \"No\"");
            }

            public override object ConvertTo(ITypeDescriptorContext context, CultureInfo culture, object value, Type destinationType)
            {
                if (destinationType == typeof(string))
                {
                    return Convert.ToBoolean(value) ? Language.Yes : Language.No;
                }

                return base.ConvertTo(context, culture, value, destinationType) ?? throw new InvalidOperationException("Base conversion returned null.");
            }

            public override bool GetStandardValuesSupported(ITypeDescriptorContext context)
            {
                return true;
            }

            public override StandardValuesCollection GetStandardValues(ITypeDescriptorContext context)
            {
                bool[] bools = { true, false };
                return new StandardValuesCollection(bools);
            }
        }

        public class TabColorConverter : TypeConverter
        {
            public override bool CanConvertFrom(ITypeDescriptorContext context, Type sourceType)
            {
                return sourceType == typeof(string) || sourceType == typeof(Color) || base.CanConvertFrom(context, sourceType);
            }

            public override bool CanConvertTo(ITypeDescriptorContext context, Type destinationType)
            {
                return destinationType == typeof(string) || destinationType == typeof(Color) || base.CanConvertTo(context, destinationType);
            }

            public override object ConvertFrom(ITypeDescriptorContext context, CultureInfo culture, object value)
            {
                if (value == null || (value is string str && string.IsNullOrWhiteSpace(str)))
                {
                    return string.Empty;
                }

                if (value is string stringValue)
                {
                    return stringValue;
                }

                if (value is Color colorValue)
                {
                    if (colorValue.IsEmpty)
                    {
                        return string.Empty;
                    }

                    if (colorValue.IsNamedColor)
                    {
                        return colorValue.Name;
                    }

                    if (colorValue.A == 255)
                    {
                        return $"#{colorValue.R:X2}{colorValue.G:X2}{colorValue.B:X2}";
                    }

                    return $"#{colorValue.A:X2}{colorValue.R:X2}{colorValue.G:X2}{colorValue.B:X2}";
                }

                return base.ConvertFrom(context, culture, value);
            }

            public override object ConvertTo(ITypeDescriptorContext context, CultureInfo culture, object value, Type destinationType)
            {
                if (destinationType == typeof(string))
                {
                    if (value == null || (value is string str && string.IsNullOrWhiteSpace(str)))
                    {
                        return string.Empty;
                    }
                    return value.ToString() ?? string.Empty;
                }

                if (destinationType == typeof(Color))
                {
                    if (value is string colorString && !string.IsNullOrWhiteSpace(colorString))
                    {
                        try
                        {
                            return ColorTranslator.FromHtml(colorString);
                        }
                        catch (Exception)
                        {
                            return Color.Empty;
                        }
                    }

                    return Color.Empty;
                }

                return base.ConvertTo(context, culture, value, destinationType);
            }
        }
    }
}
